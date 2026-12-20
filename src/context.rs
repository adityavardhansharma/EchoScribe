//! What's around the cursor when a dictation starts: the focused Hyprland window (so the app's
//! rule and personality apply) and the selected text (for command mode and actions).

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub class: String,
    pub title: String,
}

impl App {
    /// A short human name: the class, title-cased, or the window title's last part.
    pub fn label(&self) -> String {
        if self.class.is_empty() {
            return "Unknown app".into();
        }
        let base = self.class.rsplit('.').next().unwrap_or(&self.class);
        let mut c = base.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => "Unknown app".into(),
        }
    }
}

/// The focused window, from `hyprctl activewindow -j`.
pub fn active_app() -> App {
    let out = Command::new("hyprctl").args(["activewindow", "-j"]).stderr(Stdio::null()).output();
    let Ok(out) = out else { return App::default() };
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    App { class: v["class"].as_str().unwrap_or("").to_string(), title: v["title"].as_str().unwrap_or("").to_string() }
}

fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Option<String> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let mut s = String::new();
                child.stdout.take()?.read_to_string(&mut s).ok()?;
                return st.success().then_some(s);
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

/// The highlighted text (Wayland primary selection). Empty when nothing is selected.
pub fn selection() -> String {
    let mut c = Command::new("wl-paste");
    c.args(["--primary", "--no-newline", "--type", "text"]);
    run_with_timeout(c, Duration::from_millis(400)).unwrap_or_default()
}

fn run_bytes_with_timeout(mut cmd: Command, timeout: Duration, max_bytes: usize) -> Option<Vec<u8>> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                if !st.success() {
                    return None;
                }
                let mut out = Vec::new();
                child.stdout.take()?.take(max_bytes as u64 + 1).read_to_end(&mut out).ok()?;
                return (out.len() <= max_bytes).then_some(out);
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

/// A saved clipboard payload with its MIME type, so pasting a dictation preserves images and
/// non-text items instead of clobbering them with empty text.
#[derive(Clone, Debug)]
pub struct ClipSnapshot {
    pub mime: String,
    pub data: Vec<u8>,
}

pub fn clipboard_snapshot() -> Option<ClipSnapshot> {
    let mut list = Command::new("wl-paste");
    list.arg("--list-types");
    let types = run_with_timeout(list, Duration::from_millis(250))?;
    let mimes: Vec<&str> = types.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let pick = ["image/png", "image/jpeg", "image/webp", "text/plain;charset=utf-8", "text/plain"]
        .into_iter()
        .find(|wanted| mimes.iter().any(|m| m.eq_ignore_ascii_case(wanted)))
        .or_else(|| mimes.iter().copied().find(|m| m.starts_with("text/")))?;
    let mut get = Command::new("wl-paste");
    get.args(["--no-newline", "--type", pick]);
    let data = run_bytes_with_timeout(get, Duration::from_millis(400), 16 * 1024 * 1024)?;
    Some(ClipSnapshot { mime: pick.to_string(), data })
}

pub fn clipboard() -> Option<String> {
    let mut c = Command::new("wl-paste");
    c.args(["--no-newline", "--type", "text"]);
    run_with_timeout(c, Duration::from_millis(400))
}

/// Some apps don't publish a primary selection; copy and read the clipboard, putting the old
/// clipboard back afterwards. Terminals get Ctrl+Shift+C: a bare Ctrl+C there would interrupt
/// the running program.
pub fn selection_via_copy(terminal: bool) -> String {
    let before = clipboard();
    let keys: &[&str] = if terminal { &["-M", "ctrl", "-M", "shift", "c", "-m", "shift", "-m", "ctrl"] } else { &["-M", "ctrl", "c", "-m", "ctrl"] };
    let _ = Command::new("wtype").args(keys).status();
    std::thread::sleep(Duration::from_millis(120));
    let got = clipboard().unwrap_or_default();
    if let Some(b) = before {
        if b != got {
            crate::output::copy(&b);
            return got;
        }
        return String::new();
    }
    got
}

/// The selection, trying the primary selection first. `group` is the app rule's group.
pub fn selected_text(group: &str) -> String {
    let s = selection();
    if !s.trim().is_empty() {
        return s;
    }
    selection_via_copy(group == "Terminal")
}

/// Names and terms visible in the focused window, read by OCR (grim + tesseract). Used only
/// as a spelling hint for the cleanup model.
pub fn screen_terms() -> Vec<String> {
    let out = Command::new("hyprctl").args(["activewindow", "-j"]).stderr(Stdio::null()).output();
    let Ok(out) = out else { return Vec::new() };
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    let (Some(x), Some(y), Some(w), Some(h)) = (v["at"][0].as_i64(), v["at"][1].as_i64(), v["size"][0].as_i64(), v["size"][1].as_i64()) else {
        return Vec::new();
    };
    let shot = format!("{}/echoscribe-ocr.png", std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into()));
    let ok = Command::new("grim").args(["-g", &format!("{x},{y} {w}x{h}"), &shot]).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !ok {
        return Vec::new();
    }
    let mut c = Command::new("tesseract");
    c.args([shot.as_str(), "stdout", "-l", "eng", "--psm", "11"]);
    let text = run_with_timeout(c, Duration::from_secs(4)).unwrap_or_default();
    let _ = std::fs::remove_file(&shot);
    let mut terms: Vec<String> = Vec::new();
    for raw in text.split_whitespace() {
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        let cap = w.chars().next().is_some_and(char::is_uppercase);
        let mixed = w.chars().skip(1).any(char::is_uppercase) || (w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(char::is_alphabetic));
        if w.chars().count() >= 3 && (cap || mixed) && w.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') && !terms.iter().any(|t| t == w) {
            terms.push(w.to_string());
        }
        if terms.len() >= 40 {
            break;
        }
    }
    terms
}

/// The deepest descendant of `pid` (a terminal's running shell or program).
fn deepest_child(pid: u32) -> u32 {
    let mut cur = pid;
    for _ in 0..8 {
        let kids = std::fs::read_dir(format!("/proc/{cur}/task"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok())
            .flat_map(|c| c.split_whitespace().filter_map(|p| p.parse::<u32>().ok()).collect::<Vec<_>>())
            .max();
        match kids {
            Some(k) => cur = k,
            None => break,
        }
    }
    cur
}

/// The project folder behind the focused window: a terminal's working directory, or a folder in
/// `project_dirs` named in an editor's title.
pub fn project_dir(project_dirs: &[String]) -> Option<std::path::PathBuf> {
    let out = Command::new("hyprctl").args(["activewindow", "-j"]).stderr(Stdio::null()).output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let title = v["title"].as_str().unwrap_or("");
    if let Some(pid) = v["pid"].as_u64() {
        let cwd = std::fs::read_link(format!("/proc/{}/cwd", deepest_child(pid as u32))).ok();
        if let Some(c) = cwd.filter(|c| *c != crate::config::home()) {
            return Some(c);
        }
    }
    for d in project_dirs {
        for e in std::fs::read_dir(crate::config::expand(d)).ok()?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.len() >= 3 && title.contains(&name) {
                return Some(e.path());
            }
        }
    }
    None
}

/// Spelling hints for code mode: the repository, its branch, and its file names.
pub fn dev_terms(project_dirs: &[String]) -> Vec<String> {
    let Some(dir) = project_dir(project_dirs) else { return Vec::new() };
    // `output()` on a thread: `ls-files` can outgrow a pipe buffer, which a wait-then-read
    // timeout would deadlock on.
    let git = |args: &[&str]| {
        let mut c = Command::new("git");
        c.arg("-C").arg(&dir).args(args).stderr(Stdio::null()).stdin(Stdio::null());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || drop(tx.send(c.output())));
        rx.recv_timeout(Duration::from_millis(500)).ok()?.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    };
    let mut terms = Vec::new();
    if let Some(top) = git(&["rev-parse", "--show-toplevel"]) && let Some(name) = std::path::Path::new(top.trim()).file_name() {
        terms.push(name.to_string_lossy().to_string());
    }
    if let Some(b) = git(&["branch", "--show-current"]).map(|b| b.trim().to_string()).filter(|b| !b.is_empty()) {
        terms.push(b);
    }
    if let Some(files) = git(&["ls-files"]) {
        for f in files.lines().take(400) {
            let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if stem.len() >= 4 && !terms.contains(&stem) && !["README", "LICENSE", "index", "main", "mod", "Cargo"].contains(&stem.as_str()) {
                terms.push(stem);
            }
            if terms.len() >= 40 {
                break;
            }
        }
    }
    terms
}
