//! Real logos for the apps you dictate into. A window class (or an app's name) is matched to a
//! desktop entry, the entry's icon is found in the icon themes, and Rune decodes it off the UI
//! thread. Anything that can't be found falls back to a monogram, so every app shows something.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

struct Entry {
    stem: String,
    wm_class: String,
    name: String,
    icon: String,
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn data_dirs() -> Vec<PathBuf> {
    let home = crate::config::home();
    vec![home.join(".local/share"), home.join(".local/share/flatpak/exports/share"), PathBuf::from("/var/lib/flatpak/exports/share"), PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")]
}

fn entries() -> &'static Vec<Entry> {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out = Vec::new();
        for dir in data_dirs() {
            let Ok(rd) = std::fs::read_dir(dir.join("applications")) else { continue };
            for f in rd.flatten() {
                let path = f.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('='))).unwrap_or("").trim().to_string();
                let icon = get("Icon");
                if icon.is_empty() {
                    continue;
                }
                out.push(Entry { stem: norm(path.file_stem().and_then(|s| s.to_str()).unwrap_or("")), wm_class: norm(&get("StartupWMClass")), name: norm(&get("Name")), icon });
            }
        }
        out
    })
}

/// The icon name (or path) of the desktop entry that best matches a class or app name.
fn icon_name(query: &str) -> Option<String> {
    let q = norm(query);
    let last = norm(query.rsplit('.').next().unwrap_or(query));
    if q.len() < 2 {
        return None;
    }
    let all = entries();
    let pick = |f: &dyn Fn(&Entry) -> bool| all.iter().find(|e| f(e)).map(|e| e.icon.clone());
    pick(&|e| e.wm_class == q || e.stem == q)
        .or_else(|| pick(&|e| e.name == q || e.name == last))
        .or_else(|| pick(&|e| last.len() >= 3 && (e.stem.ends_with(&last) || e.wm_class == last)))
        .or_else(|| pick(&|e| last.len() >= 4 && (e.stem.contains(&last) || e.name.contains(&last) || (e.name.len() >= 4 && last.contains(&e.name)))))
        // No entry, but the class itself is often the icon's name.
        .or_else(|| Some(query.to_string()))
}

fn find_file(icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        return Path::new(icon).exists().then(|| PathBuf::from(icon));
    }
    let sizes = ["scalable", "256x256", "512x512", "128x128", "96x96", "64x64", "48x48"];
    for base in data_dirs() {
        let icons = base.join("icons");
        // A file dropped straight into the icons folder.
        for ext in ["png", "svg"] {
            let p = icons.join(format!("{icon}.{ext}"));
            if p.exists() {
                return Some(p);
            }
        }
        let mut themes = vec![icons.join("hicolor")];
        if let Ok(rd) = std::fs::read_dir(&icons) {
            themes.extend(rd.flatten().map(|d| d.path()).filter(|p| p.is_dir() && !p.ends_with("hicolor")));
        }
        for theme in themes {
            for size in sizes {
                for ext in ["svg", "png"] {
                    let p = theme.join(size).join("apps").join(format!("{icon}.{ext}"));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        for ext in ["png", "svg"] {
            let p = base.join("pixmaps").join(format!("{icon}.{ext}"));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

static WAKE: OnceLock<rune::Waker> = OnceLock::new();

/// Hands over the window's waker, so a logo that finishes decoding redraws the window.
pub fn set_waker(w: rune::Waker) {
    let _ = WAKE.set(w);
}

/// The decoded logo for a window class or app name, if one exists on this machine.
pub fn image(query: &str) -> Option<rune::Image> {
    static CACHE: OnceLock<rune::ImageCache> = OnceLock::new();
    static SEEN: OnceLock<Mutex<HashMap<String, Option<rune::Image>>>> = OnceLock::new();
    if query.trim().is_empty() {
        return None;
    }
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
    if let Some(hit) = seen.get(query) {
        return hit.clone();
    }
    let cache = CACHE.get_or_init(|| {
        rune::ImageCache::new(Arc::new(|| {
            if let Some(w) = WAKE.get() {
                w();
            }
        }))
    });
    let img = icon_name(query).and_then(|n| find_file(&n)).map(|p| cache.file(p, 96.0, 2.0));
    seen.insert(query.to_string(), img.clone());
    img
}

#[cfg(test)]
mod tests {
    #[test]
    fn norm_strips() {
        assert_eq!(super::norm("com.Slack.Desktop"), "comslackdesktop");
    }
}
