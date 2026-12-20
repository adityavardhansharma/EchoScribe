//! `echoscribe doctor` and Settings → Advanced → Diagnostics: everything EchoScribe leans on,
//! checked in one go, with what to do about each problem.

use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    /// Some(true) fine, Some(false) broken, None optional and missing.
    pub ok: Option<bool>,
    pub detail: String,
}

fn has(bin: &str) -> bool {
    Command::new("which").arg(bin).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn tool(name: &str, bin: &str, need: bool, why: &str) -> Check {
    let ok = has(bin);
    Check { name: name.into(), ok: if ok { Some(true) } else if need { Some(false) } else { None }, detail: if ok { format!("{bin} found") } else { format!("{bin} missing · {why}") } }
}

pub fn run() -> Vec<Check> {
    let cfg = crate::config::Config::load();
    let mut v = vec![
        tool("Microphone capture", "pw-record", true, "install pipewire (or ffmpeg)"),
        tool("Typing", "wtype", true, "install wtype"),
        tool("Clipboard", "wl-copy", true, "install wl-clipboard"),
        tool("Keyring", "secret-tool", true, "install libsecret"),
        tool("Window detection", "hyprctl", true, "Hyprland is needed for app rules"),
        tool("Audio files", "ffmpeg", false, "needed to transcribe dropped files"),
        tool("Sounds and read aloud", "pw-play", false, "install pipewire-audio"),
        tool("Names on screen", "tesseract", false, "install tesseract and grim"),
        tool("Notifications", "notify-send", false, "install libnotify"),
    ];
    // Microphones.
    let mics = crate::audio::mics();
    v.push(Check {
        name: "Microphones".into(),
        ok: Some(!mics.is_empty() || cfg.mic == "phone"),
        detail: if mics.is_empty() { "PipeWire lists no inputs".into() } else { format!("{} input{} · using {}", mics.len(), if mics.len() == 1 { "" } else { "s" }, if cfg.mic.is_empty() { "the default".to_string() } else { cfg.mic.clone() }) },
    });
    // Keys.
    let keys: Vec<&str> = crate::secrets::PROVIDERS.iter().copied().filter(|p| crate::secrets::has(p)).collect();
    v.push(Check {
        name: "API keys".into(),
        ok: Some(!keys.is_empty() || crate::providers::local_available()),
        detail: if keys.is_empty() { "No keys in the keyring · add one in Providers".into() } else { format!("In the keyring: {}", keys.join(", ")) },
    });
    let model_provider = crate::providers::provider_of(&cfg.model);
    v.push(Check {
        name: "Transcriber".into(),
        ok: Some(model_provider == "local" && crate::providers::local_available() || crate::secrets::has(model_provider)),
        detail: format!(
            "{} · {}{}",
            cfg.model,
            if model_provider == "local" || crate::secrets::has(model_provider) { "ready" } else { "no key for it" },
            if cfg.live_text && crate::live::supports(&cfg.model) { " · live streaming" } else { "" }
        ),
    });
    v.push(Check {
        name: "Capture & cleanup".into(),
        ok: Some(true),
        detail: format!(
            "pre-roll {} · {} ms release tail · {} ({} · fuzzy {}%)",
            if cfg.preroll { "on" } else { "off" },
            cfg.release_tail_ms,
            cfg.cleanup.engine,
            cfg.cleanup.strength(),
            cfg.fuzzy
        ),
    });
    v.push(Check {
        name: "Local model".into(),
        ok: if crate::providers::local_available() { Some(true) } else { None },
        detail: if crate::providers::local_available() { format!("{} with {}", cfg.local_bin, cfg.local_model) } else { "not set up (optional, for offline)".into() },
    });
    // Hyprland bindings.
    let lua = crate::hypr::path();
    let included = crate::hypr::installed();
    v.push(Check {
        name: "Hotkeys".into(),
        ok: Some(lua.exists() && included),
        detail: match (lua.exists(), included) {
            (true, true) => match crate::hypr::errors() {
                Some(e) => format!("loaded, but Hyprland reports: {e}"),
                None => format!("EchoScribe owns its shortcuts · {} to talk", crate::hypr::pretty(&cfg, "dictate")),
            },
            (true, false) => "echoscribe.lua isn't loaded from hyprland.lua yet · run `echoscribe bindings`".into(),
            _ => "Shortcuts not written yet · run `echoscribe bindings`".into(),
        },
    });
    // Accessibility bus.
    let atspi = Command::new("busctl").args(["--user", "status", "org.a11y.Bus"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    v.push(Check {
        name: "Cursor context".into(),
        ok: if cfg.caret_context { Some(atspi) } else { None },
        detail: if atspi { "AT-SPI bus is running".into() } else { "AT-SPI bus not found · spacing and password-field checks are off".into() },
    });
    // The daemon and the phone link.
    let running = crate::ipc::running();
    v.push(Check { name: "EchoScribe running".into(), ok: Some(running), detail: if running { "the background app answers".into() } else { "not running · open EchoScribe".into() } });
    let bridged = crate::phone::bridged() || (running && crate::ipc::send("phone-status").is_some_and(|r| r.starts_with("bridged")));
    v.push(Check {
        name: "EchoConnect link".into(),
        ok: if bridged { Some(true) } else { None },
        detail: if bridged {
            let phones = crate::phone::phones();
            match phones.iter().find(|p| p.online) {
                Some(p) => format!("{} is connected through EchoFiles", p.name),
                None => "EchoFiles is connected; no phone online".into(),
            }
        } else {
            "EchoFiles isn't connected (optional: phone as microphone)".into()
        },
    });
    v
}

pub fn print() {
    for c in run() {
        let mark = match c.ok {
            Some(true) => "ok  ",
            Some(false) => "FAIL",
            None => " -- ",
        };
        println!("{mark}  {:<20} {}", c.name, c.detail);
    }
}
