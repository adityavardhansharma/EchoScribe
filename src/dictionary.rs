//! The local "close words" pass: after transcription and cleanup, runs of one to three heard
//! words that sound or spell close to a dictionary word (or one of its aliases) are replaced by
//! the word's exact spelling.

use crate::config::Word;

#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub heard: String,
    pub word: String,
    pub score: u8,
}

fn compact(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A rough phonetic key: vowels after the first letter dropped, doubled letters folded, and a
/// few common sound-alikes merged, so "sarvum" and "sarvam" or "ghost tea" and "ghostty" meet.
fn sound(s: &str) -> String {
    let s = compact(s).replace("ph", "f").replace("ck", "k").replace('z', "s").replace('q', "k").replace('w', "v").replace('y', "i");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && "aeiou".contains(c) {
            continue;
        }
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

fn score(heard: &str, target: &str) -> f64 {
    let (a, b) = (compact(heard), compact(target));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let ratio = a.len() as f64 / b.len() as f64;
    if !(0.75..=1.34).contains(&ratio) {
        return 0.0;
    }
    let spell = strsim::jaro_winkler(&a, &b).min(1.0).max(strsim::normalized_levenshtein(&a, &b));
    let snd = strsim::normalized_levenshtein(&sound(heard), &sound(target));
    spell.max(snd * 0.97)
}

struct Tok {
    start: usize,
    end: usize,
}

fn word_tokens(text: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        let wordy = c.is_alphanumeric() || c == '\'' || (c == '-' && start.is_some());
        match (wordy, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(Tok { start: s, end: i });
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(Tok { start: s, end: text.len() });
    }
    out
}

/// The best dictionary match for the run of words starting at token `i`.
fn best_at<'w>(text: &str, toks: &[Tok], i: usize, words: &'w [Word], limit: f64) -> Option<(usize, &'w Word, f64)> {
    let mut best: Option<(usize, &Word, f64)> = None;
    for n in 1..=3 {
        if i + n > toks.len() {
            break;
        }
        // Only join words separated by plain spaces or hyphens.
        let joined_ok = (i..i + n - 1).all(|j| text[toks[j].end..toks[j + 1].start].chars().all(|c| c == ' ' || c == '-'));
        if !joined_ok {
            break;
        }
        let span = &text[toks[i].start..toks[i + n - 1].end];
        if compact(span).len() < 3 {
            continue;
        }
        for w in words {
            if span == w.word {
                return None;
            }
            let mut s = score(span, &w.word);
            for a in &w.aliases {
                s = if compact(a) == compact(span) { 1.0 } else { s.max(score(span, a)) };
            }
            // A single short word must match exactly or through an alias.
            if n == 1 && compact(span).len() < 5 && s < 1.0 {
                continue;
            }
            if s >= limit && best.is_none_or(|(_, _, b)| s > b + 1e-9) {
                best = Some((n, w, s));
            }
        }
    }
    best
}

/// Applies the dictionary. `threshold` is a percentage (60–98).
pub fn apply(text: &str, words: &[Word], threshold: u8) -> (String, Vec<Fix>) {
    let toks = word_tokens(text);
    let limit = threshold as f64 / 100.0;
    let mut out = String::with_capacity(text.len());
    let mut fixes = Vec::new();
    let mut cursor = 0;
    let mut i = 0;
    while i < toks.len() {
        let here = best_at(text, &toks, i, words, limit);
        // If the run starting one word later fits better, this word isn't part of it.
        if let Some((_, _, s)) = here {
            if best_at(text, &toks, i + 1, words, limit).is_some_and(|(_, _, t)| t > s) {
                i += 1;
                continue;
            }
        }
        match here {
            Some((n, w, s)) => {
                let (from, to) = (toks[i].start, toks[i + n - 1].end);
                out.push_str(&text[cursor..from]);
                out.push_str(&w.word);
                let heard = &text[from..to];
                if heard != w.word {
                    fixes.push(Fix { heard: heard.to_string(), word: w.word.clone(), score: (s * 100.0).round() as u8 });
                }
                cursor = to;
                i += n;
            }
            None => i += 1,
        }
    }
    out.push_str(&text[cursor..]);
    (out, fixes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(word: &str, aliases: &[&str]) -> Word {
        Word { word: word.into(), aliases: aliases.iter().map(|a| a.to_string()).collect() }
    }

    #[test]
    fn joins_split_words_and_fixes_close_spellings() {
        let words = [w("EchoScribe", &[]), w("Hyprland", &["hyper land"]), w("Sarvam", &[])];
        let (out, fixes) = apply("the echo scribe build, after the hyper land bind and the sarvum key", &words, 82);
        assert_eq!(out, "the EchoScribe build, after the Hyprland bind and the Sarvam key");
        assert_eq!(fixes.len(), 3);
    }

    #[test]
    fn leaves_ordinary_words_alone() {
        let words = [w("Rune", &[]), w("Omarchy", &[])];
        let (out, fixes) = apply("run the tune on my archive", &words, 82);
        assert_eq!(out, "run the tune on my archive");
        assert!(fixes.is_empty());
    }
}
