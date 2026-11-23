//! Past dictations, one JSON object per line in `~/.local/share/echoscribe/history.jsonl`.
//! Text only; audio is never kept.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Entry {
    pub at: u64,
    pub text: String,
    pub raw: String,
    pub model: String,
    pub cleanup: String,
    pub languages: String,
    pub seconds: f32,
    pub latency_ms: u64,
    pub fixes: Vec<String>,
    pub copied: bool,
    /// The app it went into, its rule's group, the personality, and `Dictate`, `Command`,
    /// `Write` or an action's name.
    pub app: String,
    pub group: String,
    pub persona: String,
    pub mode: String,
    pub unsure: Vec<String>,
}

static ENCRYPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_encrypt(on: bool) {
    ENCRYPT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The history key, created in the keyring on first use.
fn key() -> Option<[u8; 32]> {
    let hex = match crate::secrets::get("history-key") {
        Some(k) => k,
        None => {
            // 32 bytes from the kernel's CSPRNG, as hex.
            let mut raw = [0u8; 32];
            std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").ok()?, &mut raw).ok()?;
            let k: String = raw.iter().map(|b| format!("{b:02x}")).collect();
            crate::secrets::set("history-key", &k).ok()?;
            k
        }
    };
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn seal(line: &str) -> Option<String> {
    use base64::Engine as _;
    use chacha20poly1305::aead::{Aead, KeyInit};
    let k = key()?;
    let cipher = chacha20poly1305::ChaCha20Poly1305::new(&k.into());
    let mut nonce = [0u8; 12];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").ok()?, &mut nonce).ok()?;
    let ct = cipher.encrypt(&nonce.into(), line.as_bytes()).ok()?;
    let mut all = nonce.to_vec();
    all.extend(ct);
    Some(format!("enc:{}", base64::engine::general_purpose::STANDARD.encode(all)))
}

fn open_line(line: &str) -> Option<String> {
    use base64::Engine as _;
    use chacha20poly1305::aead::{Aead, KeyInit};
    let Some(b) = line.strip_prefix("enc:") else { return Some(line.to_string()) };
    let raw = base64::engine::general_purpose::STANDARD.decode(b).ok()?;
    if raw.len() < 13 {
        return None;
    }
    let k = key()?;
    let cipher = chacha20poly1305::ChaCha20Poly1305::new(&k.into());
    let nonce: [u8; 12] = raw[..12].try_into().ok()?;
    String::from_utf8(cipher.decrypt(&nonce.into(), &raw[12..]).ok()?).ok()
}

fn encode(e: &Entry) -> Option<String> {
    let line = serde_json::to_string(e).ok()?;
    if ENCRYPT.load(std::sync::atomic::Ordering::Relaxed) { seal(&line) } else { Some(line) }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn path() -> std::path::PathBuf {
    data_dir().join("history.jsonl")
}

pub fn append(e: &Entry) {
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) {
        if let Some(line) = encode(e) {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Newest first, dropping entries older than `keep_days` (0 keeps nothing).
pub fn load(keep_days: u32) -> Vec<Entry> {
    let cutoff = now().saturating_sub(keep_days as u64 * 86_400);
    let mut v: Vec<Entry> = std::fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(open_line)
        .filter_map(|l| serde_json::from_str(&l).ok())
        .filter(|e: &Entry| keep_days == 0 || e.at >= cutoff)
        .collect();
    v.reverse();
    v
}

pub fn rewrite(entries_newest_first: &[Entry]) {
    let _ = std::fs::create_dir_all(data_dir());
    let text: String = entries_newest_first.iter().rev().filter_map(encode).map(|l| l + "\n").collect();
    // Beside the file, then over it: a crash mid-write must not cost the whole history.
    let tmp = path().with_extension("jsonl.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path());
    }
}

/// Writes the history as Markdown into the data folder; returns the file.
pub fn export(entries: &[Entry]) -> std::io::Result<std::path::PathBuf> {
    let mut md = String::from("# EchoScribe history\n\n");
    let mut day = String::new();
    for e in entries {
        let (d, t) = when(e.at);
        if d != day {
            md.push_str(&format!("\n## {d}\n\n"));
            day = d;
        }
        md.push_str(&format!("**{t}** · {} · {}\n\n{}\n\n", if e.app.is_empty() { "—" } else { &e.app }, e.mode, e.text));
    }
    let p = data_dir().join(format!("history-{}.md", now()));
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(&p, md)?;
    Ok(p)
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}

/// "21:42", "Yesterday", "3 Nov".
/// The offset from UTC the system reports through `date +%z`, read once.
fn utc_offset() -> i64 {
    static OFF: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let sign = if s.starts_with('-') { -1 } else { 1 };
                let d = s.trim_start_matches(['+', '-']);
                let h: i64 = d.get(0..2)?.parse().ok()?;
                let m: i64 = d.get(2..4)?.parse().ok()?;
                Some(sign * (h * 3600 + m * 60))
            })
            .unwrap_or(0)
    })
}

/// The local calendar day a timestamp falls on, as days since the epoch: cheap enough to ask
/// of every entry on every frame, unlike `when`.
pub fn day(at: u64) -> i64 {
    (at as i64 + utc_offset()).div_euclid(86_400)
}

/// Calendar days between a timestamp and now: 0 today, 1 yesterday.
pub fn days_ago(at: u64) -> i64 {
    day(now()) - day(at)
}

pub fn when(at: u64) -> (String, String) {
    let local = |t: u64| -> (i64, u32, u32, u32) {
        let t = t as i64 + utc_offset();
        let days = t.div_euclid(86_400);
        let secs = t.rem_euclid(86_400) as u32;
        // Civil date from days since epoch (Howard Hinnant).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (days, d, m, secs)
    };
    let (day, d, m, secs) = local(at);
    let (today, ..) = local(now());
    let time = format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let label = match today - day {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ => format!("{d} {}", MONTHS[(m as usize).saturating_sub(1).min(11)]),
    };
    (label, time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_ago_follows_the_calendar_and_agrees_with_when() {
        let n = now();
        assert_eq!(days_ago(n), 0);
        assert_eq!(when(n).0, "Today");
        // The start of today, local time, and the last second of yesterday.
        let start = (day(n) * 86_400 - utc_offset()) as u64;
        assert_eq!(days_ago(start), 0);
        assert_eq!(days_ago(start - 1), 1);
        assert_eq!(when(start - 1).0, "Yesterday");
    }
}
