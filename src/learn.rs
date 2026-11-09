//! Suggested dictionary words: names and jargon that keep showing up in what you dictate
//! (capitalised mid-sentence, camelCase, mixed letters and digits) but aren't in your words yet.

use std::collections::HashMap;

use crate::config::{Config, data_dir};

fn path() -> std::path::PathBuf {
    data_dir().join("suggest.json")
}

fn load() -> HashMap<String, u32> {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

const COMMON: [&str; 24] = [
    "I", "I'm", "I'll", "I've", "OK", "Okay", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "January", "February", "March", "April", "June", "July", "August",
    "September", "October", "November", "December",
];

fn candidates(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut sentence_start = true;
    for raw in text.split_whitespace() {
        let w: String = raw.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        let ends = raw.ends_with(['.', '!', '?', ':']);
        if w.chars().count() >= 4 && !COMMON.contains(&w.as_str()) {
            let inner_cap = w.chars().skip(1).any(|c| c.is_uppercase());
            let mixed = w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_alphabetic());
            let cap = w.chars().next().is_some_and(|c| c.is_uppercase());
            if inner_cap || mixed || (cap && !sentence_start) {
                out.push(w);
            }
        }
        sentence_start = ends;
    }
    out
}

fn bump(words: impl IntoIterator<Item = String>, by: u32) {
    let mut m = load();
    for c in words {
        *m.entry(c).or_insert(0) += by;
    }
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string(&m) {
        let _ = std::fs::write(path(), s);
    }
}

/// A correction you made right after dictating: words now near the caret that look like a
/// fixed version of an inserted word count double.
pub fn observe_edit(inserted: &str, now_text: &str) {
    if now_text.contains(inserted.trim()) {
        return;
    }
    let ins: Vec<String> = inserted.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).collect();
    let fixed: Vec<String> = now_text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| w.chars().count() >= 4 && !ins.contains(w))
        .filter(|w| ins.iter().any(|i| i.len() >= 3 && strsim::jaro_winkler(&i.to_lowercase(), &w.to_lowercase()) > 0.78))
        .collect();
    bump(fixed, 2);
}

/// Project folder names (EchoScribe, EchoFiles, …) as suggestions.
pub fn from_projects(dirs: &[String]) -> usize {
    let mut found = Vec::new();
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(crate::config::expand(d)) {
            for e in rd.flatten().filter(|e| e.path().is_dir()) {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name.len() < 4 {
                    continue;
                }
                let inner_cap = name.chars().skip(1).any(char::is_uppercase) && name.chars().all(char::is_alphanumeric);
                if inner_cap {
                    found.push(name);
                }
            }
        }
    }
    let n = found.len();
    bump(found, 2);
    n
}

/// Words you spelled out letter by letter: almost certainly names it should learn.
pub fn observe_spelled(words: &[String]) {
    bump(words.iter().filter(|w| w.chars().count() >= 3).map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }), 2);
}

/// Counts candidate words from one finished dictation.
pub fn observe(text: &str) {
    let mut m = load();
    for c in candidates(text) {
        *m.entry(c).or_insert(0) += 1;
    }
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string(&m) {
        let _ = std::fs::write(path(), s);
    }
}

/// Words seen at least twice that aren't in the dictionary or dismissed, most frequent first.
pub fn suggestions(cfg: &Config) -> Vec<(String, u32)> {
    let known: Vec<String> = cfg.words.iter().map(|w| w.word.to_lowercase()).chain(cfg.dismissed_words.iter().map(|w| w.to_lowercase())).collect();
    let mut v: Vec<(String, u32)> = load().into_iter().filter(|(w, n)| *n >= 2 && !known.contains(&w.to_lowercase())).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(12);
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_names_not_sentence_starts() {
        let c = super::candidates("Ship it. Then ping Ravindra about EchoScribe v2 build on Friday.");
        assert_eq!(c, vec!["Ravindra", "EchoScribe"]);
    }
}
