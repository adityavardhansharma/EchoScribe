//! The Hyprland bindings EchoScribe manages, written to `~/.config/hypr/echoscribe.lua` in the
//! style of Omarchy's Lua `bindings.lua`. Nothing else in the user's Hyprland config is touched.

use std::path::PathBuf;

pub fn path() -> PathBuf {
    crate::config::home().join(".config/hypr/echoscribe.lua")
}

pub fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "echoscribe".into())
}

pub fn render() -> String {
    format!(
        r#"-- Managed by EchoScribe. Edit in the app (Hotkeys), not here.
-- Include it from bindings.lua with:  dofile(os.getenv("HOME") .. "/.config/hypr/echoscribe.lua")
local es = "{exe}"

-- Right Ctrl: hold to talk with the default model. Both modifier variants are registered
-- because holding Right Ctrl sets the CTRL modifier for its own release.
o.bind("CONTROL_R", "Dictate (hold)", es .. " start")
o.bind("CTRL + CONTROL_R", nil, es .. " start")
o.bind("CONTROL_R", "Send dictation", es .. " stop", {{ release = true }})
o.bind("CTRL + CONTROL_R", nil, es .. " stop", {{ release = true }})

-- Right Alt: command mode. Hold with text selected and say what to change; with nothing
-- selected it writes. Both modifier variants, as for Right Ctrl.
o.bind("ALT_R", "Command mode", es .. " command-start")
o.bind("ALT + ALT_R", nil, es .. " command-start")
o.bind("ALT_R", "Send command", es .. " command-stop", {{ release = true }})
o.bind("ALT + ALT_R", nil, es .. " command-stop", {{ release = true }})

-- Actions palette, personality cycling and undo.
o.bind("SUPER + CTRL + SPACE", "Actions palette", es .. " palette")
o.bind("SUPER + CTRL + P", "Next personality", es .. " persona next")
o.bind("SUPER + CTRL + Z", "Undo last dictation", es .. " undo")
o.bind("SUPER + CTRL + R", "Retry failed dictation", es .. " retry")
o.bind("SUPER + CTRL + N", "Dictate a note", es .. " note")
o.bind("SUPER + CTRL + L", "Long-form recording", es .. " long")
o.bind("SUPER + CTRL + S", "Read selection aloud", es .. " speak")
o.bind("SUPER + CTRL + I", "Incognito", es .. " incognito")
o.bind("SUPER + CTRL + PERIOD", "Pause dictation", es .. " pause")
o.bind("SUPER + CTRL + V", "Paste last dictation", es .. " paste-last")
o.bind("SUPER + CTRL + U", "Undo cleanup", es .. " undo-cleanup")
o.bind("SUPER + CTRL + H", "Hinglish on/off", es .. " hinglish")
o.bind("SUPER + CTRL + C", "Code mode", es .. " code")

-- Tap to toggle with a fixed model.
hl.unbind("F9")
hl.unbind("SUPER + CTRL + X")
o.bind("F9", "Dictate (alt model)", es .. " toggle --slot alt")
o.bind("SUPER + CTRL + X", "Dictate (Indic model)", es .. " toggle --slot indic")
"#,
        exe = exe()
    )
}

/// Hyprland window rules for the palette and the overlay's blur, for hyprland.conf.
pub const RULES: &str = "windowrule = float, title:^(EchoScribe Actions)$\nwindowrule = center, title:^(EchoScribe Actions)$\nwindowrule = pin, title:^(EchoScribe Actions)$\nwindowrule = float, title:^(EchoScribe Landing)$\nwindowrule = center, title:^(EchoScribe Landing)$\nwindowrule = pin, title:^(EchoScribe Landing)$\nlayerrule = blur, echoscribe-overlay\nlayerrule = ignorealpha 0.05, echoscribe-overlay";

pub fn write() -> std::io::Result<PathBuf> {
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(&p, render())?;
    Ok(p)
}
