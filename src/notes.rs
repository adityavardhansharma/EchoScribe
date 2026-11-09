//! Notes: a scratchpad you can dictate into without picking an app first, plus long-form
//! recordings (meetings, thinking out loud) saved with a summary and action items.

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub at: u64,
    pub title: String,
    pub body: String,
    /// `scratch`, `long` or `file`.
    pub kind: String,
}

fn path() -> std::path::PathBuf {
    data_dir().join("notes.json")
}

pub fn load() -> Vec<Note> {
    let mut v: Vec<Note> = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if !v.iter().any(|n| n.id == "scratch") {
        v.insert(0, Note { id: "scratch".into(), at: crate::history::now(), title: "Scratchpad".into(), body: String::new(), kind: "scratch".into() });
    }
    v
}

pub fn save(notes: &[Note]) {
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string_pretty(notes) {
        let _ = std::fs::write(path(), s);
    }
}

/// Appends a dictation to the scratchpad, on its own paragraph.
pub fn append_scratch(text: &str) {
    let mut v = load();
    if let Some(n) = v.iter_mut().find(|n| n.id == "scratch") {
        if !n.body.trim().is_empty() {
            n.body.push_str("\n\n");
        }
        n.body.push_str(text.trim());
        n.at = crate::history::now();
    }
    save(&v);
}

pub fn add(title: &str, body: &str, kind: &str) -> String {
    let mut v = load();
    let id = format!("n{}", crate::history::now());
    v.insert(1.min(v.len()), Note { id: id.clone(), at: crate::history::now(), title: title.to_string(), body: body.to_string(), kind: kind.to_string() });
    save(&v);
    id
}

pub fn to_markdown(n: &Note) -> String {
    let (day, time) = crate::history::when(n.at);
    format!("# {}\n\n_{} {}_\n\n{}\n", n.title, day, time, n.body)
}
