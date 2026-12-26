//! The telemetry inspector: a separate window that shows everything the game's
//! telemetry stream sends, for checking what the game exposes (#6631).
//!
//! Frames are only converted to JSON while the window is open or a recording
//! is running, so the inspector costs nothing otherwise. The window only reads:
//! it never triggers game actions.

use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage, SerializeOptions};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::session::Output;
use crate::telemetry::{pb, TelemetryStatus};

pub const WINDOW: &str = "telemetry";
const LOG_LEN: usize = 300;

static DESCRIPTORS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/telemetry_descriptors.bin"));

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Section {
    value: Value,
    count: u64,
    at: DateTime<Utc>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LogEntry {
    at: DateTime<Utc>,
    value: Value,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    status: TelemetryStatus,
    frames: u64,
    /// Frames per second over the last second.
    rate: f32,
    /// Which top-level sections the most recent frame contained.
    last_frame_sections: Vec<String>,
    sections: BTreeMap<String, Section>,
    events: VecDeque<LogEntry>,
    records: VecDeque<LogEntry>,
    actions: Value,
    recording: Option<String>,
}

#[derive(Default)]
struct State {
    open: bool,
    dirty: bool,
    snap: Snapshot,
    recording: Option<BufWriter<File>>,
    rate_window: VecDeque<DateTime<Utc>>,
}

struct Inspector {
    app: AppHandle,
    pool: DescriptorPool,
    state: Mutex<State>,
}

static INSPECTOR: OnceLock<Inspector> = OnceLock::new();

pub fn to_json<M: Message>(msg: &M, name: &str) -> Value {
    let Some(i) = INSPECTOR.get() else { return Value::Null };
    let Some(desc) = i.pool.get_message_by_name(&format!("sc.game.telemetry.v1.{name}")) else { return Value::Null };
    let Ok(dynamic) = DynamicMessage::decode(desc, msg.encode_to_vec().as_slice()) else { return Value::Null };
    let opts = SerializeOptions::new().use_proto_field_name(true).skip_default_fields(false).stringify_64_bit_integers(false);
    dynamic.serialize_with_options(serde_json::value::Serializer, &opts).unwrap_or(Value::Null)
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let i = INSPECTOR.get()?;
    let mut s = i.state.lock().ok()?;
    Some(f(&mut s))
}

fn push(log: &mut VecDeque<LogEntry>, entry: LogEntry) {
    log.push_back(entry);
    while log.len() > LOG_LEN {
        log.pop_front();
    }
}

pub fn start(app: &AppHandle) {
    let pool = DescriptorPool::decode(DESCRIPTORS).expect("embedded telemetry descriptors");
    let _ = INSPECTOR.set(Inspector { app: app.clone(), pool, state: Mutex::new(State::default()) });
    tauri::async_runtime::spawn(async {
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        loop {
            tick.tick().await;
            let Some(i) = INSPECTOR.get() else { continue };
            let snap = with(|s| {
                if let Some(w) = &mut s.recording {
                    let _ = w.flush();
                }
                (s.open && s.dirty).then(|| {
                    s.dirty = false;
                    s.snap.clone()
                })
            })
            .flatten();
            if let Some(snap) = snap {
                let _ = i.app.emit_to(WINDOW, "telemetry-snapshot", snap);
            }
        }
    });
}

pub fn status(status: &TelemetryStatus) {
    with(|s| {
        s.snap.status = status.clone();
        s.dirty = true;
    });
}

pub fn actions(list: &pb::ListTriggerableActionsResponse) {
    let v = to_json(list, "ListTriggerableActionsResponse");
    with(|s| {
        s.snap.actions = v;
        s.dirty = true;
    });
}

pub fn records(out: &[Output]) {
    let now = Utc::now();
    with(|s| {
        for o in out {
            let value = serde_json::to_value(o).unwrap_or(Value::Null);
            if cfg!(debug_assertions) {
                eprintln!("[telemetry] record {value}");
            }
            push(&mut s.snap.records, LogEntry { at: now, value });
        }
        s.dirty = true;
    });
}

pub fn frame(frame: &pb::TelemetryStreamResponse) {
    let wanted = with(|s| s.open || s.recording.is_some()).unwrap_or(false);
    let now = Utc::now();
    if !wanted {
        with(|s| s.snap.frames += 1);
        return;
    }
    let json = to_json(frame, "TelemetryStreamResponse");
    with(|s| {
        s.snap.frames += 1;
        s.rate_window.push_back(now);
        while s.rate_window.front().is_some_and(|t| (now - *t).num_milliseconds() > 1000) {
            s.rate_window.pop_front();
        }
        s.snap.rate = s.rate_window.len() as f32;
        if let Some(w) = &mut s.recording {
            let _ = serde_json::to_writer(&mut *w, &serde_json::json!({ "at": now, "frame": json }));
            let _ = w.write_all(b"\n");
        }
        let Value::Object(map) = json else { return };
        s.snap.last_frame_sections = map.keys().cloned().collect();
        for (key, value) in map {
            if key == "events" {
                if let Some(list) = value.get("events").and_then(Value::as_array) {
                    for ev in list {
                        push(&mut s.snap.events, LogEntry { at: now, value: ev.clone() });
                    }
                }
            }
            let count = s.snap.sections.get(&key).map_or(0, |x| x.count) + 1;
            s.snap.sections.insert(key, Section { value, count, at: now });
        }
        s.dirty = true;
    });
}

/// The inspector is open or a recording is running.
pub fn busy() -> bool {
    with(|s| s.open || s.recording.is_some()).unwrap_or(false)
}

pub fn window_closed() {
    with(|s| s.open = false);
}

/// Async on purpose: creating a window in a synchronous command freezes the app on Windows.
#[tauri::command(async)]
pub fn telemetry_open_dashboard(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        return w.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Fleetyards Overlay · Telemetry")
        .inner_size(980.0, 900.0)
        .min_inner_size(520.0, 400.0)
        .build()
        .map_err(|e| e.to_string())?;
    with(|s| {
        s.open = true;
        s.dirty = true;
    });
    Ok(())
}

#[tauri::command]
pub fn telemetry_snapshot() -> Snapshot {
    with(|s| {
        s.open = true;
        s.snap.clone()
    })
    .unwrap_or_default()
}

fn recordings_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("telemetry-recordings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Starts or stops writing every frame to a JSON Lines file. Returns the file path while recording.
#[tauri::command]
pub fn telemetry_set_recording(app: AppHandle, on: bool) -> Result<Option<String>, String> {
    let path = if on {
        let p = recordings_dir(&app)?.join(format!("{}.jsonl", Utc::now().format("%Y-%m-%d_%H-%M-%S")));
        Some((File::create(&p).map_err(|e| e.to_string())?, p.display().to_string()))
    } else {
        None
    };
    Ok(with(|s| {
        if let Some(mut w) = s.recording.take() {
            let _ = w.flush();
        }
        s.snap.recording = path.as_ref().map(|(_, p)| p.clone());
        s.recording = path.map(|(f, _)| BufWriter::new(f));
        s.dirty = true;
        s.snap.recording.clone()
    })
    .flatten())
}

#[tauri::command]
pub fn telemetry_open_recordings(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = recordings_dir(&app)?;
    app.opener().open_path(dir.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}
