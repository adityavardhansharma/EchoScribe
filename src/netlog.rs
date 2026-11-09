//! "What left this machine": one line per network call — when, to whom, why, what kind of data
//! and how much, what context rode along, and whether it worked. Never the content itself.
//! Kept in `~/.local/share/echoscribe/network.jsonl`, the newest 1,000 calls.

use std::io::Write;
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Call {
    pub at: u64,
    pub provider: String,
    pub host: String,
    /// transcribe, cleanup, assistant, transliterate, read aloud, live words, key check…
    pub purpose: String,
    /// "4.2 s audio (134 KB)", "812 characters".
    pub sent: String,
    /// Context included: window title, screen names, text before the cursor, clipboard…
    #[serde(default)]
    pub context: Vec<String>,
    pub ms: u64,
    pub ok: bool,
    #[serde(default)]
    pub error: String,
}

fn path() -> std::path::PathBuf {
    data_dir().join("network.jsonl")
}

static LOCK: Mutex<()> = Mutex::new(());

pub fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

pub fn audio(pcm_len: usize) -> String {
    let secs = pcm_len as f32 / crate::audio::RATE as f32;
    format!("{secs:.1} s audio ({} KB)", (pcm_len * 2 + 44) / 1024)
}

/// Starts timing one call; finish it with [`Pending::done`].
pub struct Pending {
    call: Call,
    t: Instant,
}

pub fn start(provider: &str, url: &str, purpose: &str, sent: String, context: Vec<String>) -> Pending {
    Pending { call: Call { at: crate::history::now(), provider: provider.into(), host: host_of(url), purpose: purpose.into(), sent, context, ..Call::default() }, t: Instant::now() }
}

impl Pending {
    pub fn done<T>(mut self, r: &Result<T, String>) {
        self.call.ms = self.t.elapsed().as_millis() as u64;
        self.call.ok = r.is_ok();
        if let Err(e) = r {
            self.call.error = e.chars().take(160).collect();
        }
        record(&self.call);
    }
}

pub fn record(c: &Call) {
    let _g = LOCK.lock().unwrap();
    let _ = std::fs::create_dir_all(data_dir());
    let p = path();
    // Trim to the newest 1,000 every so often.
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 600_000) {
        let keep: Vec<String> = std::fs::read_to_string(&p).unwrap_or_default().lines().rev().take(1000).map(String::from).collect();
        let _ = std::fs::write(&p, keep.into_iter().rev().collect::<Vec<_>>().join("\n") + "\n");
    }
    if let (Ok(mut f), Ok(line)) = (std::fs::OpenOptions::new().create(true).append(true).open(&p), serde_json::to_string(c)) {
        let _ = writeln!(f, "{line}");
    }
}

/// Newest first.
pub fn load(limit: usize) -> Vec<Call> {
    let s = std::fs::read_to_string(path()).unwrap_or_default();
    s.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(limit).collect()
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}

/// What context a cleanup or assistant message carries, from its labelled sections.
pub fn context_in(user: &str) -> Vec<String> {
    let mut v = Vec::new();
    for (needle, name) in [
        ("Window title:", "window title"),
        ("Names visible on screen:", "names on screen"),
        ("Text just before the cursor", "text before the cursor"),
        ("replying to", "message being replied to"),
        ("Selected text", "selected text"),
        ("Already written", "earlier part of this dictation"),
    ] {
        if user.contains(needle) {
            v.push(name.to_string());
        }
    }
    v
}
