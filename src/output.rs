//! Putting the text where the cursor is, the way the app wants it: typed with `wtype` (with
//! Shift+Enter line breaks for chat apps that send on Enter), pasted, pasted as rich text, or
//! pasted into a terminal. Also undo of the last insertion and auto-send.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use crate::config::AppRule;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landed {
    Typed,
    Pasted,
    Copied,
    /// Went into EchoScribe's own notes.
    Saved,
    /// A command ran; nothing was inserted.
    Done,
    /// Nowhere to type: held in the landing pad.
    Held,
}

fn wtype(args: &[&str]) -> bool {
    Command::new("wtype").args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn wl_copy_bytes(bytes: &[u8], mime: Option<&str>) -> bool {
    let mut cmd = Command::new("wl-copy");
    if let Some(m) = mime {
        cmd.args(["--type", m]);
    }
    let Ok(mut c) = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    let ok = c.stdin.take().is_some_and(|mut s| s.write_all(bytes).is_ok());
    ok && c.wait().is_ok_and(|s| s.success())
}

fn wl_copy(text: &str, mime: Option<&str>) -> bool {
    wl_copy_bytes(text.as_bytes(), mime)
}

pub fn copy(text: &str) -> bool {
    wl_copy(text, None)
}

/// Characters typed by the last insertion, for undo.
static LAST: Mutex<usize> = Mutex::new(0);
static LAST_TEXT: Mutex<String> = Mutex::new(String::new());
/// Whether the last insertion was pasted into a non-terminal app (instant Ctrl+Z undo).
static LAST_CTRL_Z: Mutex<bool> = Mutex::new(false);
/// When and where it happened: undo only acts on the same window, soon after.
static LAST_AT: Mutex<Option<(std::time::Instant, crate::context::App)>> = Mutex::new(None);

pub fn last_text() -> String {
    LAST_TEXT.lock().unwrap().clone()
}

/// True when a dictation was inserted into the currently focused app within the last 90 seconds.
pub fn has_recent_insertion() -> bool {
    *LAST.lock().unwrap() > 0
        && LAST_AT.lock().unwrap().as_ref().is_some_and(|(t, app)| t.elapsed() < Duration::from_secs(90) && *app == crate::context::active_app())
}

pub fn press(key: &str) {
    wtype(&["-k", key]);
}

/// Selects the last insertion by walking back over it with Shift+Left.
pub fn select_last() -> usize {
    let n = (*LAST.lock().unwrap()).min(4000);
    let mut args: Vec<&str> = vec!["-M", "shift"];
    for _ in 0..n {
        args.push("-k");
        args.push("Left");
    }
    args.extend(["-m", "shift"]);
    wtype(&args);
    n
}

fn type_text(text: &str, shift_enter: bool) -> bool {
    if !shift_enter || !text.contains('\n') {
        return wtype(&["-d", "1", "--", text]);
    }
    let mut first = true;
    for line in text.split('\n') {
        if !first && !wtype(&["-M", "shift", "-k", "Return", "-m", "shift"]) {
            return false;
        }
        first = false;
        if !line.is_empty() && !wtype(&["-d", "1", "--", line]) {
            return false;
        }
    }
    true
}

fn paste(content: &str, mime: Option<&str>, terminal: bool, restore: bool) -> bool {
    let before = if restore { crate::context::clipboard_snapshot() } else { None };
    if !wl_copy(content, mime) {
        return false;
    }
    std::thread::sleep(Duration::from_millis(55));
    let ok = if terminal { wtype(&["-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl"]) } else { wtype(&["-M", "ctrl", "v", "-m", "ctrl"]) };
    if let Some(b) = before {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            wl_copy_bytes(&b.data, Some(&b.mime));
        });
    }
    ok
}

/// Inserts `text` per the app's rule. `text` may contain Markdown when the rule allows it.
pub fn deliver(text: &str, rule: &AppRule, restore_clipboard: bool, send: bool, paste_over: usize) -> Result<Landed, String> {
    // Preserve literal backticks and asterisks in terminals even when Markdown is off.
    let plain = if (rule.markdown || rule.group == "Terminal") && rule.output != "Rich" { text.to_string() } else { crate::md::to_plain(text) };
    let shift_enter = rule.newline == "Shift+Enter";
    // Long text appears at once when pasted; chat apps with Shift+Enter can still paste
    // single-paragraph messages instantly instead of typing char-by-char.
    let output = if rule.output == "Type" && paste_over > 0 && plain.chars().count() > paste_over && (!shift_enter || !plain.contains('\n')) { "Paste" } else { rule.output.as_str() };
    let landed = match output {
        "Paste" if paste(&plain, None, false, restore_clipboard) => Some(Landed::Pasted),
        "Rich" if paste(&crate::md::to_html(text), Some("text/html"), false, restore_clipboard) => Some(Landed::Pasted),
        "Terminal" if paste(&plain, None, true, restore_clipboard) => Some(Landed::Pasted),
        _ if type_text(&plain, shift_enter) => Some(Landed::Typed),
        _ => None,
    };
    match landed {
        Some(l) => {
            *LAST.lock().unwrap() = plain.chars().count();
            *LAST_TEXT.lock().unwrap() = plain.clone();
            *LAST_CTRL_Z.lock().unwrap() = l == Landed::Pasted && rule.group != "Terminal";
            *LAST_AT.lock().unwrap() = Some((std::time::Instant::now(), crate::context::active_app()));
            if send {
                std::thread::sleep(Duration::from_millis(60));
                wtype(&["-k", "Return"]);
            }
            Ok(l)
        }
        None if copy(&plain) => Ok(Landed::Copied),
        None => Err("Could not type or copy the text".into()),
    }
}

/// Deletes what the last insertion typed: uses instant Ctrl+Z when it was pasted into a
/// non-terminal app, otherwise Backspace. Only in the same window and within two minutes.
pub fn undo_last() -> usize {
    let fresh = LAST_AT.lock().unwrap().as_ref().is_some_and(|(t, app)| t.elapsed() < std::time::Duration::from_secs(120) && *app == crate::context::active_app());
    if !fresh {
        return 0;
    }
    let n = std::mem::take(&mut *LAST.lock().unwrap()).min(4000);
    let ctrl_z = std::mem::take(&mut *LAST_CTRL_Z.lock().unwrap());
    if n == 0 {
        return 0;
    }
    if ctrl_z && wtype(&["-M", "ctrl", "z", "-m", "ctrl"]) {
        return n;
    }
    let mut args: Vec<&str> = Vec::with_capacity(n * 2);
    for _ in 0..n {
        args.push("-k");
        args.push("BackSpace");
    }
    for chunk in args.chunks(400) {
        wtype(chunk);
    }
    n
}

/// Desktop notification, for errors when the overlay is hidden.
pub fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send").args(["-a", "EchoScribe", title, body]).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}
