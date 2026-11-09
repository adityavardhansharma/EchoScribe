//! EchoScribe's own log: what the engine did and why something failed, for Settings → Advanced
//! and bug reports. `~/.local/share/echoscribe/echoscribe.log`, rotated at 512 KB. Text you
//! dictate is never written here.

use std::io::Write;
use std::sync::Mutex;

use crate::config::data_dir;

static LOCK: Mutex<()> = Mutex::new(());

pub fn path() -> std::path::PathBuf {
    data_dir().join("echoscribe.log")
}

pub fn info(msg: impl AsRef<str>) {
    write("info", msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    write("warn", msg.as_ref());
}

fn write(level: &str, msg: &str) {
    if std::env::var_os("ECHOSCRIBE_DEBUG").is_some() {
        eprintln!("echoscribe: {level}: {msg}");
    }
    let _g = LOCK.lock().unwrap();
    let _ = std::fs::create_dir_all(data_dir());
    let p = path();
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(&p, p.with_extension("log.1"));
    }
    let (day, time) = crate::history::when(crate::history::now());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{day} {time} {level:<4} {}", msg.replace('\n', " "));
    }
}

/// The last `n` lines, newest last.
pub fn tail(n: usize) -> Vec<String> {
    let s = std::fs::read_to_string(path()).unwrap_or_default();
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
    let _ = std::fs::remove_file(path().with_extension("log.1"));
}
