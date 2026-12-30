//! Process and port lookups through the Win32 API (no netstat/tasklist windows flashing up).

use super::Game;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

/// A file of the game; Windows ignores case by itself.
pub fn resolve(root: &Path, file: &str) -> PathBuf {
    root.join(file)
}

pub fn find_game() -> Option<Game> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("StarCitizen.exe") {
                found = Some(entry.th32ProcessID);
                break;
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
        let pid = found?;
        Some(Game { pid, exe: image_path(pid).unwrap_or_default() })
    }
}

fn image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// How long the process has been running.
pub fn process_age(pid: u32) -> Option<Duration> {
    let started = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [created, exited, kernel, user] = &mut t;
        let ok = GetProcessTimes(h, created, exited, kernel, user) != 0;
        CloseHandle(h);
        ok.then(|| (u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime))?
    };
    // In 100 ns since 1601, which is this long before the Unix epoch.
    let since_1601 = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()? + Duration::from_secs(11_644_473_600);
    Some(since_1601.saturating_sub(Duration::from_micros(started / 10)))
}

fn table(af: u16) -> Vec<u8> {
    unsafe {
        let mut size = 0u32;
        GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, af as u32, TCP_TABLE_OWNER_PID_LISTENER, 0);
        let mut buf = vec![0u8; size as usize + 256];
        size = buf.len() as u32;
        if GetExtendedTcpTable(buf.as_mut_ptr().cast(), &mut size, 0, af as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
            return Vec::new();
        }
        buf
    }
}

/// (host, port) for every TCP port the process listens on.
pub fn listening_ports(pid: u32) -> Vec<(String, u16)> {
    let mut out = Vec::new();
    unsafe {
        let buf = table(AF_INET);
        if !buf.is_empty() {
            let t = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
            for r in rows.iter().filter(|r| r.dwOwningPid == pid) {
                let addr = std::net::Ipv4Addr::from(u32::from_be(r.dwLocalAddr));
                let host = if addr.is_unspecified() { "127.0.0.1".to_string() } else { addr.to_string() };
                out.push((host, u16::from_be(r.dwLocalPort as u16)));
            }
        }
        let buf = table(AF_INET6);
        if !buf.is_empty() {
            let t = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
            for r in rows.iter().filter(|r| r.dwOwningPid == pid) {
                let port = u16::from_be(r.dwLocalPort as u16);
                if !out.iter().any(|(_, p)| *p == port) {
                    out.push(("[::1]".to_string(), port));
                }
            }
        }
    }
    out
}
