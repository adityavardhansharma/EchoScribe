//! The Hyprland shortcuts EchoScribe owns. They are written to `~/.config/hypr/echoscribe.lua`,
//! which `hyprland.lua` loads last; every key is unbound before it is bound, so these win over
//! Omarchy's defaults and whatever the user's `bindings.lua` put on the same keys. The only
//! other thing touched is one include line at the end of `hyprland.lua` (backed up first).

use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::config::Config;

/// One thing a shortcut can do. `release` makes it hold-to-talk: `press` runs on the way down
/// and `release` on the way up.
pub struct Act {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub press: &'static str,
    pub release: Option<&'static str>,
    /// In Hyprland's spelling: `CONTROL_R`, `SUPER + CTRL + SPACE`.
    pub default: &'static str,
}

const fn tap(id: &'static str, title: &'static str, detail: &'static str, press: &'static str, default: &'static str) -> Act {
    Act { id, title, detail, press, release: None, default }
}

pub const ACTS: &[Act] = &[
    Act { id: "dictate", title: "Dictate", detail: "Hold to talk, release to send. Double-tap for hands-free", press: "start", release: Some("stop"), default: "CONTROL_R" },
    Act { id: "command", title: "Command mode", detail: "Hold with text selected and say what to change; with nothing selected, it writes", press: "command-start", release: Some("command-stop"), default: "ALT_R" },
    tap("palette", "Actions palette", "Transform the selection without speaking", "palette", "SUPER + CTRL + SPACE"),
    tap("persona", "Next personality", "Cycles By app → each personality", "persona next", "SUPER + CTRL + P"),
    tap("undo", "Undo last dictation", "Deletes what EchoScribe just typed", "undo", "SUPER + CTRL + Z"),
    tap("retry", "Retry failed dictation", "Sends the kept audio again", "retry", "SUPER + CTRL + R"),
    tap("note", "Dictate a note", "Into the scratchpad in Notes; nothing is typed", "note", "SUPER + CTRL + N"),
    tap("long", "Long-form recording", "Meetings and thinking out loud; tap again to stop, summary after", "long", "SUPER + CTRL + L"),
    tap("speak", "Read selection aloud", "Sarvam's voice reads what you selected", "speak", "SUPER + CTRL + S"),
    tap("incognito", "Incognito", "Nothing is kept or learned until you turn it off", "incognito", "SUPER + CTRL + I"),
    tap("pause", "Pause and resume", "Stops listening for an interruption; the recording carries on after", "pause", "SUPER + CTRL + PERIOD"),
    tap("paste-last", "Paste last dictation", "Types it again where the cursor is now", "paste-last", "SUPER + CTRL + V"),
    tap("undo-cleanup", "Undo cleanup", "Swaps the last dictation for exactly what was heard", "undo-cleanup", "SUPER + CTRL + U"),
    tap("hinglish", "Hinglish on or off", "Indic model, Latin script, whatever the app", "hinglish", "SUPER + CTRL + H"),
    tap("code", "Code mode", "Editors and terminals → everywhere → off", "code", "SUPER + CTRL + C"),
    tap("alt", "Dictate with the second model", "Tap to start, tap to send", "toggle --slot alt", "F9"),
    tap("indic", "Dictate with the Indic model", "Tap to start, tap to send", "toggle --slot indic", "SUPER + CTRL + X"),
];

pub fn act(id: &str) -> Option<&'static Act> {
    ACTS.iter().find(|a| a.id == id)
}

/// The shortcut for an action: the user's, or the default. Empty means unbound.
pub fn combo(cfg: &Config, id: &str) -> String {
    match cfg.hotkeys.get(id) {
        Some(c) => c.clone(),
        None => act(id).map(|a| a.default.to_string()).unwrap_or_default(),
    }
}

/// The modifier a key is, when it is one: holding it sets that modifier for its own release.
pub fn lone_mod(key: &str) -> Option<&'static str> {
    Some(match key {
        "CONTROL_R" | "CONTROL_L" => "CTRL",
        "ALT_R" | "ALT_L" => "ALT",
        "SHIFT_R" | "SHIFT_L" => "SHIFT",
        "SUPER_R" | "SUPER_L" => "SUPER",
        _ => return None,
    })
}

/// A shortcut as keycap labels: `SUPER + CTRL + PERIOD` → Super, Ctrl, `.`
pub fn caps(combo: &str) -> Vec<String> {
    combo
        .split(" + ")
        .filter(|p| !p.is_empty())
        .map(|p| {
            match p {
                "SUPER" => "Super",
                "CTRL" => "Ctrl",
                "ALT" => "Alt",
                "SHIFT" => "Shift",
                "CONTROL_R" => "Right Ctrl",
                "ALT_R" => "Right Alt",
                "SHIFT_R" => "Right Shift",
                "SUPER_R" => "Right Super",
                "SPACE" => "Space",
                "RETURN" => "Enter",
                "TAB" => "Tab",
                "BACKSPACE" => "⌫",
                "DELETE" => "Del",
                "INSERT" => "Ins",
                "HOME" => "Home",
                "END" => "End",
                "PAGE_UP" => "PgUp",
                "PAGE_DOWN" => "PgDn",
                "PRINT" => "PrtSc",
                "PAUSE" => "Pause",
                "LEFT" => "←",
                "RIGHT" => "→",
                "UP" => "↑",
                "DOWN" => "↓",
                "PERIOD" => ".",
                "COMMA" => ",",
                "SLASH" => "/",
                "SEMICOLON" => ";",
                "APOSTROPHE" => "'",
                "BRACKETLEFT" => "[",
                "BRACKETRIGHT" => "]",
                "BACKSLASH" => "\\",
                "MINUS" => "-",
                "EQUAL" => "=",
                "GRAVE" => "`",
                other => other,
            }
            .to_string()
        })
        .collect()
}

/// A shortcut in a sentence: "Right Ctrl", "Super Ctrl Space". "no key" when unbound.
pub fn pretty(cfg: &Config, id: &str) -> String {
    let c = caps(&combo(cfg, id));
    if c.is_empty() { "no key".into() } else { c.join(" ") }
}

pub fn path() -> PathBuf {
    crate::config::home().join(".config/hypr/echoscribe.lua")
}

fn main_config() -> PathBuf {
    crate::config::home().join(".config/hypr/hyprland.lua")
}

pub fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "echoscribe".into())
}

/// The submap the app switches Hyprland to while it records a shortcut. It has no binds
/// anyone types, so every key (Super chords included) reaches the window.
const RECORD: &str = "echoscribe-record";

const INCLUDE: &str = r#"pcall(dofile, os.getenv("HOME") .. "/.config/hypr/echoscribe.lua") -- EchoScribe shortcuts. Keep this last: they take precedence."#;

/// Text safe inside a double-quoted Lua string.
fn lua_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

pub fn render(cfg: &Config) -> String {
    let mut out = format!(
        r#"-- Managed by EchoScribe and rewritten whenever a shortcut changes: set them in the app
-- (Hotkeys), not here. hyprland.lua loads this last and every key is unbound before it is
-- bound, so these win over Omarchy's defaults and anything in bindings.lua.
local es = "{exe}"

local function take(keys)
  pcall(hl.unbind, keys)
end

local function tap(keys, desc, cmd, opts)
  opts = opts or {{}}
  opts.description = desc
  hl.bind(keys, hl.dsp.exec_cmd(es .. " " .. cmd), opts)
end

-- Hold a chord: the release half ignores modifiers (they have usually changed by then) and
-- only runs after its own press, so letting go of the key in other chords does nothing.
local function hold(keys, desc, press, release)
  local held = false
  hl.bind(keys, function()
    held = true
    hl.exec_cmd(es .. " " .. press)
  end, {{ description = desc }})
  hl.bind(keys, function()
    if held then
      held = false
      hl.exec_cmd(es .. " " .. release)
    end
  end, {{ release = true, transparent = true, ignore_mods = true, non_consuming = true }})
end

-- The app switches to this while it records a shortcut, so no bind eats the keys. Hyprland
-- drops a submap with nothing in it, so it holds one bind nobody types: a way out.
pcall(hl.define_submap, "{RECORD}", function()
  hl.bind("SUPER + CTRL + ALT + SHIFT + F12", hl.dsp.submap("reset"))
end)
"#,
        exe = lua_escape(&exe())
    );
    for a in ACTS {
        let keys = combo(cfg, a.id);
        if keys.is_empty() {
            out.push_str(&format!("\n-- {}: no shortcut\n", a.title));
            continue;
        }
        out.push_str(&format!("\n-- {}\n", a.title));
        // A modifier on its own sets its modifier for its own events, so both spellings are bound.
        let variants: Vec<String> = match lone_mod(&keys) {
            Some(m) => vec![keys.clone(), format!("{m} + {keys}")],
            None => vec![keys.clone()],
        };
        for v in &variants {
            out.push_str(&format!("take(\"{v}\")\n"));
        }
        match (a.release, lone_mod(&keys)) {
            (Some(release), Some(_)) => {
                for v in &variants {
                    out.push_str(&format!("tap(\"{v}\", \"{} (hold)\", \"{}\")\n", a.title, a.press));
                    out.push_str(&format!("tap(\"{v}\", \"{}: send\", \"{release}\", {{ release = true }})\n", a.title));
                }
            }
            (Some(release), None) => out.push_str(&format!("hold(\"{keys}\", \"{} (hold)\", \"{}\", \"{release}\")\n", a.title, a.press)),
            (None, _) => {
                for v in &variants {
                    out.push_str(&format!("tap(\"{v}\", \"{}\", \"{}\")\n", a.title, a.press));
                }
            }
        }
    }
    out
}

/// Hyprland window rules for the palette and the overlay's blur, for hyprland.conf.
pub const RULES: &str = "windowrule = float, title:^(EchoScribe Actions)$\nwindowrule = center, title:^(EchoScribe Actions)$\nwindowrule = pin, title:^(EchoScribe Actions)$\nwindowrule = float, title:^(EchoScribe Landing)$\nwindowrule = center, title:^(EchoScribe Landing)$\nwindowrule = pin, title:^(EchoScribe Landing)$\nlayerrule = blur, echoscribe-overlay\nlayerrule = ignorealpha 0.05, echoscribe-overlay";

/// Writes beside the file and renames over it: Hyprland reloads on change and must never read
/// half of `hyprland.lua`.
/// A symlinked config (dotfiles) is written through to its target, so the link survives.
fn write_atomic(p: &std::path::Path, text: &str) -> std::io::Result<()> {
    let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let tmp = real.with_extension("lua.echoscribe-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &real)
}

/// Whether the shortcuts file exists and Hyprland loads it.
pub fn installed() -> bool {
    path().exists() && included()
}

fn included() -> bool {
    let has = |p: PathBuf| std::fs::read_to_string(p).is_ok_and(|s| s.lines().any(|l| l.contains("echoscribe.lua") && !l.trim_start().starts_with("--")));
    has(main_config()) || has(crate::config::home().join(".config/hypr/bindings.lua"))
}

/// Writes the shortcuts file, makes sure `hyprland.lua` loads it last, and reloads Hyprland
/// when anything changed. Safe to call on every start. Returns whether anything changed.
pub fn install(cfg: &Config) -> std::io::Result<bool> {
    let p = path();
    let lua = render(cfg);
    let mut changed = false;
    if std::fs::read_to_string(&p).ok().as_deref() != Some(lua.as_str()) {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        write_atomic(&p, &lua)?;
        changed = true;
    }
    let main = main_config();
    if let Ok(src) = std::fs::read_to_string(&main)
        && !src.lines().any(|l| l.contains("echoscribe.lua") && !l.trim_start().starts_with("--"))
    {
        let backup = main.with_extension("lua.bak.echoscribe");
        if !backup.exists() {
            std::fs::copy(&main, &backup)?;
        }
        let sep = if src.ends_with('\n') { "" } else { "\n" };
        write_atomic(&main, &format!("{src}{sep}\n{INCLUDE}\n"))?;
        changed = true;
    }
    if changed {
        reload();
    }
    Ok(changed)
}

fn hyprctl(args: &[&str]) -> Option<String> {
    let o = Command::new("hyprctl").args(args).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub fn reload() {
    let _ = hyprctl(&["reload"]);
}

/// Hyprland's config errors after a reload, if it has any.
pub fn errors() -> Option<String> {
    let e = hyprctl(&["configerrors"])?;
    let e = e.trim();
    (!e.is_empty() && e != "no errors").then(|| e.to_string())
}

/// Enter or leave the bind-free submap used while recording a shortcut.
pub fn recording(on: bool) {
    let expr = format!("hl.dsp.submap(\"{}\")", if on { RECORD } else { "reset" });
    let _ = hyprctl(&["dispatch", &expr]);
}

/// Leaves the recording submap if a crash left Hyprland in it.
pub fn recover() {
    if hyprctl(&["submap"]).is_some_and(|s| s.trim() == RECORD) {
        recording(false);
    }
}

/// What Hyprland already has on a shortcut that isn't ours: its description (or "another
/// shortcut"), so the app can say what it replaces.
pub fn taken_by(cfg: &Config, keys: &str) -> Option<String> {
    let (mask, key) = split(keys);
    let ours: Vec<(u64, String)> = ACTS
        .iter()
        .flat_map(|a| {
            let c = combo(cfg, a.id);
            let (m, k) = split(&c);
            let lone = lone_mod(&k).map(|l| (bit(l), k.clone()));
            [Some((m, k)), lone]
        })
        .flatten()
        .collect();
    if ours.iter().any(|(m, k)| *m == mask && *k == key) {
        return None;
    }
    let binds: serde_json::Value = serde_json::from_str(&hyprctl(&["binds", "-j"])?).ok()?;
    binds.as_array()?.iter().find_map(|b| {
        let same = b["key"].as_str()?.eq_ignore_ascii_case(&key) && b["modmask"].as_u64()? == mask && b["submap"].as_str().unwrap_or("").is_empty();
        same.then(|| match b["description"].as_str() {
            Some(d) if !d.is_empty() => d.to_string(),
            _ => "another shortcut".to_string(),
        })
    })
}

fn bit(m: &str) -> u64 {
    match m {
        "SHIFT" => 1,
        "CTRL" => 4,
        "ALT" => 8,
        "SUPER" => 64,
        _ => 0,
    }
}

/// A shortcut as Hyprland's modifier mask and key.
fn split(keys: &str) -> (u64, String) {
    let mut parts: Vec<&str> = keys.split(" + ").collect();
    let key = parts.pop().unwrap_or("").to_string();
    (parts.iter().map(|m| bit(m)).sum(), key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_render_with_each_key_taken_first() {
        let lua = render(&Config::default());
        assert!(lua.contains("take(\"CONTROL_R\")\ntake(\"CTRL + CONTROL_R\")\ntap(\"CONTROL_R\", \"Dictate (hold)\", \"start\")"));
        assert!(lua.contains("tap(\"CTRL + CONTROL_R\", \"Dictate: send\", \"stop\", { release = true })"));
        assert!(lua.contains("take(\"SUPER + CTRL + SPACE\")\ntap(\"SUPER + CTRL + SPACE\", \"Actions palette\", \"palette\")"));
    }

    #[test]
    fn a_changed_shortcut_replaces_the_default_and_a_cleared_one_binds_nothing() {
        let mut cfg = Config::default();
        cfg.hotkeys.insert("dictate".into(), "SUPER + D".into());
        cfg.hotkeys.insert("palette".into(), String::new());
        let lua = render(&cfg);
        assert!(lua.contains("hold(\"SUPER + D\", \"Dictate (hold)\", \"start\", \"stop\")"));
        assert!(!lua.contains("CONTROL_R"));
        assert!(!lua.contains("\"palette\""));
        assert_eq!(pretty(&cfg, "dictate"), "Super D");
        assert_eq!(pretty(&cfg, "palette"), "no key");
    }

    #[test]
    fn no_two_defaults_share_a_key() {
        for (i, a) in ACTS.iter().enumerate() {
            assert!(ACTS[i + 1..].iter().all(|b| b.default != a.default && b.id != a.id), "{}", a.id);
        }
    }

    #[test]
    fn odd_paths_stay_one_lua_string() {
        assert_eq!(lua_escape(r#"/home/a "b"\c"#), r#"/home/a \"b\"\\c"#);
    }

    #[test]
    fn masks_match_hyprland() {
        assert_eq!(split("SUPER + CTRL + N"), (68, "N".into()));
        assert_eq!(split("F9"), (0, "F9".into()));
    }
}
