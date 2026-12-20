//! Reads the blueprints a player received from Star Citizen's game logs.
//!
//! The game writes a HUD notification for every one:
//!
//! ```text
//! <2026-11-02T18:04:11.512Z> [Notice] <SHUDEvent_OnNotification> Added notification "Received Blueprint: Arbor MH1 Mining Laser: " [12] to queue. ...
//! ```
//!
//! Only the names leave this module. The rest of a log carries account ids,
//! other players' handles and locations. The format and its quirks are in
//! fleetyards/fleetyards `docs/findings/star-citizen-game-log-blueprints.md`;
//! this follows the website's `blueprintLog.ts` and `blueprintTranslation.ts`.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

const NOTIFICATION: &str = "<SHUDEvent_OnNotification>";
const NOTIFICATION_TEXT: &str = "Added notification \"";
const ENGLISH_MARKER: &str = "Received Blueprint:";

/// What the community translations write instead, for when their `global.ini` is gone.
const TRANSLATED_MARKERS: [&str; 6] =
    ["Plano Recibido:", "Planimetría Recibida:", "Plan Reçu :", "Progetto Ricevuto:", "Blueprint Recebido:", "획득한 설계도:"];

/// PTU and tech-preview blueprints are wiped with their environment.
pub const CHANNELS: [&str; 2] = ["LIVE", "HOTFIX"];

/// The executable line follows system details whose length varies by machine.
const HEADER_BYTES: u64 = 65536;

/// What the API accepts.
pub const MAX_NAME_LENGTH: usize = 255;
pub const MAX_NAMES: usize = 5000;
const MAX_KEYS: usize = 100;

const NOTIFICATION_KEY: &str = "crafting_hud_notification_received_blueprint";
const QUOTES: [char; 6] = ['"', '\'', '‘', '’', '“', '”'];

/// Without `<EM4>`-style markup, NFC, whitespace runs as one space.
pub fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tag = &rest[i..];
        match markup_len(tag) {
            Some(n) => rest = &tag[n..],
            None => {
                out.push('<');
                rest = &tag[1..];
            }
        }
    }
    out.push_str(rest);
    out.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `<EM>`, `<EM4>`, `</em4>` …
fn markup_len(tag: &str) -> Option<usize> {
    let b = tag.as_bytes();
    let mut i = 1;
    if b.get(i) == Some(&b'/') {
        i += 1;
    }
    if !b.get(i..i + 2)?.eq_ignore_ascii_case(b"em") {
        return None;
    }
    i += 2;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    (b.get(i) == Some(&b'>')).then_some(i + 1)
}

/// Where `marker` starts and ends in `text`, ignoring case. Lowercasing can
/// change a string's length, so this walks the original text.
fn find_ignoring_case(text: &str, marker: &str) -> Option<(usize, usize)> {
    let wanted: Vec<char> = marker.chars().flat_map(char::to_lowercase).collect();
    for (start, _) in text.char_indices() {
        let mut matched = 0;
        for (offset, c) in text[start..].char_indices() {
            for lc in c.to_lowercase() {
                if wanted.get(matched) != Some(&lc) {
                    matched = usize::MAX;
                    break;
                }
                matched += 1;
            }
            if matched == usize::MAX {
                break;
            }
            if matched == wanted.len() {
                return Some((start, start + offset + c.len_utf8()));
            }
        }
    }
    None
}

/// How a blueprint can be announced: a translation's own wording first, then the known ones.
pub struct Markers(Vec<String>);

impl Markers {
    pub fn new(translated: &[String]) -> Self {
        let mut all: Vec<String> = translated.to_vec();
        all.push(ENGLISH_MARKER.into());
        all.extend(TRANSLATED_MARKERS.iter().map(|m| m.to_string()));
        Markers(all)
    }

    /// The leftmost marker in `text`; the earlier one in the list where two start together.
    fn find<'a>(&'a self, text: &str) -> Option<(&'a str, usize, usize)> {
        self.0
            .iter()
            .filter_map(|m| find_ignoring_case(text, m).map(|(s, e)| (m.as_str(), s, e)))
            .min_by_key(|(_, start, _)| *start)
    }
}

impl Default for Markers {
    fn default() -> Self {
        Markers::new(&[])
    }
}

#[derive(Debug, PartialEq)]
pub struct Receipt {
    pub name: String,
    /// Announced in another language than the game's own English.
    pub translated: bool,
}

/// Where `"` ends a name: `" [12] to queue`.
fn queue_suffix(rest: &str) -> Option<usize> {
    rest.match_indices('"').map(|(i, _)| i).find(|&i| {
        let after = rest[i + 1..].trim_start();
        let Some(digits) = after.strip_prefix('[') else { return false };
        let Some(close) = digits.find(']') else { return false };
        !digits[..close].is_empty()
            && digits[..close].bytes().all(|b| b.is_ascii_digit())
            && digits[close + 1..].trim_start().starts_with("to queue")
    })
}

pub fn parse_line(line: &str, markers: &Markers) -> Option<Receipt> {
    if !line.contains(NOTIFICATION) {
        return None;
    }
    let raw = &line[line.find(NOTIFICATION_TEXT)? + NOTIFICATION_TEXT.len()..];
    let text = plain_text(raw);
    let (marker, _, end) = markers.find(&text)?;
    let rest = &text[end..];
    let name_end = queue_suffix(rest).or_else(|| rest.rfind('"'));
    let name = name_end.map_or(rest, |e| &rest[..e]).trim_end();
    let name = name.strip_suffix(':').unwrap_or(name).trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_LENGTH {
        return None;
    }
    let translated = !marker.eq_ignore_ascii_case(ENGLISH_MARKER);
    Some(Receipt { name: name.to_string(), translated })
}

/// The folder above Bin64 in the header's `Executable: …\StarCitizen\LIVE\Bin64\StarCitizen.exe`.
pub fn log_channel(header: &str) -> Option<String> {
    let line = header.lines().find(|l| l.contains("Executable: "))?;
    let path = line[line.find("Executable: ")? + 12..].trim();
    let segments: Vec<&str> = path.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    let bin = segments.iter().position(|s| s.eq_ignore_ascii_case("bin64"))?;
    (bin >= 1).then(|| segments[bin - 1].to_ascii_uppercase())
}

/// A log without a readable header is still read: it can't be told apart
/// from a LIVE one, and a log that isn't the game's has no notifications.
pub fn importable(channel: Option<&str>) -> bool {
    channel.is_none_or(|c| CHANNELS.contains(&c))
}

fn lines(file: File, mut each: impl FnMut(&str)) {
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    while reader.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
        let line = String::from_utf8_lossy(&buf);
        each(line.trim_end_matches(['\r', '\n']));
        buf.clear();
    }
}

/// The names in one log, or none if it isn't from LIVE or HOTFIX.
pub fn read_log(path: &Path, markers: &Markers) -> std::io::Result<Vec<Receipt>> {
    let mut header = Vec::new();
    File::open(path)?.take(HEADER_BYTES).read_to_end(&mut header)?;
    if !importable(log_channel(&String::from_utf8_lossy(&header)).as_deref()) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    lines(File::open(path)?, |line| out.extend(parse_line(line, markers)));
    Ok(out)
}

/// Each name once, ignoring case, as first received.
pub fn unique_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    names.into_iter().filter(|n| seen.insert(n.to_lowercase())).take(MAX_NAMES).map(str::to_string).collect()
}

/// How a translation names things, for names logged in its language.
#[derive(Default)]
pub struct Translation {
    pub markers: Vec<String>,
    keys_by_name: HashMap<String, Vec<String>>,
}

/// What a name is looked up by: also without quotes, as the server does.
pub fn name_key(name: &str) -> String {
    let unquoted: String = name.nfkc().filter(|c| !QUOTES.contains(c) && *c != '`').collect();
    plain_text(&unquoted).to_lowercase()
}

impl Translation {
    /// A `global.ini`: lines of `key=text`, the key with `,P` where the text has a placeholder.
    pub fn read(&mut self, file: File) {
        lines(file, |line| self.line(line));
    }

    fn line(&mut self, line: &str) {
        let Some(sep) = line.find('=').filter(|&i| i > 0) else { return };
        let key = line[..sep].trim_start_matches('\u{feff}').trim();
        let key = key.strip_suffix(",P").unwrap_or(key).to_lowercase();
        let text = &line[sep + 1..];
        if key == NOTIFICATION_KEY {
            let Some(at) = text.find("%s") else { return };
            let marker = plain_text(&text[..at]);
            if !marker.is_empty() && !self.markers.contains(&marker) {
                self.markers.push(marker);
            }
            return;
        }
        // Everything else is prose; a name is only looked up among names.
        if !key.contains("name") && !key.starts_with("mission_item") && !key.starts_with("item_") {
            return;
        }
        if key.chars().count() > MAX_NAME_LENGTH || text.chars().count() > MAX_NAME_LENGTH {
            return;
        }
        let name = name_key(text);
        if name.is_empty() {
            return;
        }
        let keys = self.keys_by_name.entry(name).or_default();
        if keys.len() < MAX_KEYS && !keys.contains(&key) {
            keys.push(key);
        }
    }

    pub fn keys_for(&self, name: &str) -> Option<&[String]> {
        self.keys_by_name.get(&name_key(name)).map(Vec::as_slice)
    }
}

/// `<install>/<CHANNEL>` folders whose logs count.
pub fn channel_dirs(install: &Path) -> Vec<PathBuf> {
    CHANNELS.iter().map(|c| crate::telemetry::resolve(install, c)).filter(|d| d.is_dir()).collect()
}

/// `Game.log` and every log in `logbackups/`.
pub fn log_files(channel: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(crate::telemetry::resolve(channel, "logbackups"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")))
        .collect();
    out.sort();
    let current = crate::telemetry::resolve(channel, "Game.log");
    if current.is_file() {
        out.push(current);
    }
    out
}

/// A translation's files: `data/Localization/<language>/global.ini`.
pub fn translation_files(channel: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(crate::telemetry::resolve(channel, "data/Localization"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| crate::telemetry::resolve(&e.path(), "global.ini"))
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt_line(name: &str) -> String {
        format!(
            "<2026-11-02T18:04:11.512Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [12] to queue. New queue size: 1, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]"
        )
    }

    fn header(env: &str) -> String {
        format!("Log started on Sun Nov  2 18:00:00 2026\r\nBuild(10234567) 02 Nov 26 (10:12:41)\r\nExecutable: C:\\Program Files\\Roberts Space Industries\\StarCitizen\\{env}\\Bin64\\StarCitizen.exe")
    }

    fn name(line: &str) -> Option<String> {
        parse_line(line, &Markers::default()).map(|r| r.name)
    }

    #[test]
    fn reads_a_received_blueprint() {
        assert_eq!(
            parse_line(&receipt_line("Arbor MH1 Mining Laser"), &Markers::default()),
            Some(Receipt { name: "Arbor MH1 Mining Laser".into(), translated: false })
        );
    }

    #[test]
    fn keeps_quotes_and_colons_in_the_name() {
        assert_eq!(name(&receipt_line("Custodian \"Desert Shadow\" SMG")).as_deref(), Some("Custodian \"Desert Shadow\" SMG"));
        assert_eq!(name(&receipt_line("5CA 'Akura'")).as_deref(), Some("5CA 'Akura'"));
        assert_eq!(name(&receipt_line("Odyssey II: Helmet")).as_deref(), Some("Odyssey II: Helmet"));
    }

    #[test]
    fn reads_translated_receipts() {
        for (text, expected) in [
            ("Plano Recibido: Arbor MH1", "Arbor MH1"),
            ("Planimetría Recibida: Arbor MH1", "Arbor MH1"),
            ("<EM4>[BP]</EM4> Plano recibido: <EM4>Arbor</EM4> MH1", "Arbor MH1"),
            ("Plan Reçu\u{a0}: Arbor MH1", "Arbor MH1"),
            ("획득한 설계도: Arbor MH1", "Arbor MH1"),
        ] {
            let line = receipt_line("X").replace("Received Blueprint: X", text);
            assert_eq!(parse_line(&line, &Markers::default()), Some(Receipt { name: expected.into(), translated: true }), "{text}");
        }
    }

    #[test]
    fn reads_a_receipt_worded_as_a_translation_file_says() {
        let line = receipt_line("Aspis").replace("Received Blueprint", "Bauplan");
        assert_eq!(name(&line), None);
        let markers = Markers::new(&["Bauplan:".into()]);
        assert_eq!(parse_line(&line, &markers), Some(Receipt { name: "Aspis".into(), translated: true }));
    }

    #[test]
    fn ignores_other_lines() {
        assert_eq!(
            name("<x> [Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted: Salvage\" [3] to queue."),
            None
        );
        assert_eq!(name("<x> [Notice] chat: Received Blueprint: Fake: "), None);
        let truncated = format!("<x> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {}", "x".repeat(300));
        assert_eq!(name(&truncated), None);
    }

    #[test]
    fn reads_the_channel_from_the_header() {
        assert_eq!(log_channel(&header("LIVE")).as_deref(), Some("LIVE"));
        assert_eq!(log_channel(&header("ptu")).as_deref(), Some("PTU"));
        assert_eq!(log_channel("Log started"), None);
        assert!(importable(Some("LIVE")) && importable(Some("HOTFIX")) && importable(None));
        assert!(!importable(Some("PTU")) && !importable(Some("EPTU")));
    }

    #[test]
    fn reads_live_logs_only() {
        let dir = std::env::temp_dir().join(format!("fy-overlay-blueprints-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let live = dir.join("live.log");
        std::fs::write(&live, [header("LIVE"), receipt_line("Aspis"), "<x> other".into(), receipt_line("Aither")].join("\r\n")).unwrap();
        let ptu = dir.join("ptu.log");
        std::fs::write(&ptu, [header("PTU"), receipt_line("Aspis")].join("\n")).unwrap();
        let names: Vec<String> = read_log(&live, &Markers::default()).unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["Aspis", "Aither"]);
        assert!(read_log(&ptu, &Markers::default()).unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_each_name_once() {
        assert_eq!(unique_names(["Aspis", "IceDive", "aspis"]), ["Aspis", "IceDive"]);
    }

    #[test]
    fn reads_a_translation() {
        let mut t = Translation::default();
        for line in [
            "\u{feff}foo=bar",
            "crafting_hud_notification_received_blueprint,P=<EM4>[BP]</EM4> Plano recibido: %s",
            "item_Name_a,P=Casco  Argus",
            "item_Desc_a=Un casco",
            "ui_x=Otro",
            "item_Nameb=<EM4>Casco</EM4> 'Argus'",
        ] {
            t.line(line);
        }
        assert_eq!(t.markers, ["[BP] Plano recibido:"]);
        assert_eq!(t.keys_for("casco argus"), Some(&["item_name_a".to_string(), "item_nameb".to_string()][..]));
        assert_eq!(t.keys_for("Otro"), None);

        let mut none = Translation::default();
        none.line("crafting_hud_notification_received_blueprint,P=%s");
        none.line("crafting_hud_notification_received_blueprint=Plano");
        assert!(none.markers.is_empty());
    }
}
