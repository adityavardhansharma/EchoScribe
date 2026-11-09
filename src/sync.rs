//! Sharing your words, personalities and snippets between devices (EchoFlow on Android, another
//! laptop) through a folder you already sync (rclone, Syncthing, EchoFiles). Merges are additive:
//! nothing is deleted on another device because it's missing here.

use serde::{Deserialize, Serialize};

use crate::config::{Config, Personality, Snippet, Word, expand};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    pub updated: u64,
    pub device: String,
    pub words: Vec<Word>,
    pub personalities: Vec<Personality>,
    pub snippets: Vec<Snippet>,
}

fn file(cfg: &Config) -> Option<std::path::PathBuf> {
    (!cfg.sync_dir.trim().is_empty()).then(|| expand(cfg.sync_dir.trim()).join("echoscribe-shared.json"))
}

fn device() -> String {
    std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()).unwrap_or_else(|_| "laptop".into())
}

pub fn push(cfg: &Config) -> Result<(), String> {
    let Some(f) = file(cfg) else { return Ok(()) };
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let s = Shared { updated: crate::history::now(), device: device(), words: cfg.words.clone(), personalities: cfg.personalities.clone(), snippets: cfg.snippets.clone() };
    std::fs::write(&f, serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Merges the shared file into `cfg`. Returns how many items were added.
pub fn pull(cfg: &mut Config) -> usize {
    let Some(f) = file(cfg) else { return 0 };
    let Some(s) = std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<Shared>(&t).ok()) else { return 0 };
    let mut added = 0;
    for w in s.words {
        if !cfg.words.iter().any(|x| x.word.eq_ignore_ascii_case(&w.word)) && !cfg.dismissed_words.iter().any(|d| d.eq_ignore_ascii_case(&w.word)) {
            cfg.words.push(w);
            added += 1;
        }
    }
    for p in s.personalities {
        if !cfg.personalities.iter().any(|x| x.id == p.id) {
            cfg.personalities.push(p);
            added += 1;
        }
    }
    for n in s.snippets {
        if !cfg.snippets.iter().any(|x| x.trigger.eq_ignore_ascii_case(&n.trigger)) {
            cfg.snippets.push(n);
            added += 1;
        }
    }
    added
}
