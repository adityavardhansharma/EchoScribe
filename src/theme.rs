//! Following the Omarchy theme: its background and foreground replace the stage and ink, its
//! accent tints the light. Ember stays ember.

use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub stage: [u8; 3],
    pub ink: [u8; 3],
    pub accent: [u8; 3],
}

static CURRENT: RwLock<Option<Palette>> = RwLock::new(None);

fn hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_matches('"').strip_prefix('#')?;
    Some([u8::from_str_radix(h.get(0..2)?, 16).ok()?, u8::from_str_radix(h.get(2..4)?, 16).ok()?, u8::from_str_radix(h.get(4..6)?, 16).ok()?])
}

fn read() -> Option<Palette> {
    let name = std::process::Command::new("omarchy-theme-current").output().ok()?;
    let slug = String::from_utf8_lossy(&name.stdout).trim().to_lowercase().replace(' ', "-");
    let dirs = [crate::config::home().join(".local/share/omarchy/themes").join(&slug), crate::config::home().join(".config/omarchy/themes").join(&slug), std::path::PathBuf::from("/usr/share/omarchy/themes").join(&slug)];
    let text = dirs.iter().find_map(|d| std::fs::read_to_string(d.join("colors.toml")).ok())?;
    let get = |k: &str| text.lines().find_map(|l| l.split_once('=').filter(|(a, _)| a.trim() == k).and_then(|(_, v)| hex(v)));
    Some(Palette { stage: get("darker_background").or(get("background"))?, ink: get("foreground")?, accent: get("accent")? })
}

/// Loads the theme when following is on; clears it otherwise.
pub fn apply(follow: bool) {
    *CURRENT.write().unwrap() = if follow { read() } else { None };
}

pub fn current() -> Option<Palette> {
    *CURRENT.read().unwrap()
}

pub fn css(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
