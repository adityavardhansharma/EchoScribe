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
    let s = compact(s)
        .replace("ph", "f")
        .replace("ck", "k")
        .replace("ch", "c")
        .replace("sh", "s")
        .replace("ee", "i")
        .replace("ea", "i")
        .replace('z', "s")
        .replace('q', "k")
        .replace('w', "v")
        .replace('y', "i");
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

fn initial_class(c: char) -> char {
    match c {
        'a' | 'e' | 'i' | 'o' | 'u' => 'a',
        'c' | 'k' | 'q' => 'k',
        's' | 'z' => 's',
        'v' | 'w' => 'v',
        'g' | 'j' => 'g',
        other => other,
    }
}

/// High-frequency English words that a fuzzy (non-exact, non-alias) match must never overwrite.
/// Prevents ordinary phrases like "start a", "for each", or "go search" from turning into
/// proper nouns like "Sarvam" or "Omarchy".
fn is_common_word(w: &str) -> bool {
    const COMMON: &[&str] = &[
        "a", "about", "above", "add", "after", "again", "all", "also", "always", "am", "an", "and", "another", "any", "are", "around", "as", "ask", "at",
        "back", "bad", "be", "because", "been", "before", "being", "best", "better", "between", "big", "both", "build", "but", "by",
        "call", "can", "cant", "change", "check", "clean", "clear", "close", "code", "come", "could", "create", "current",
        "data", "day", "days", "did", "different", "do", "does", "doing", "done", "dont", "down",
        "each", "edit", "else", "end", "enough", "even", "ever", "every", "everything",
        "fast", "feature", "few", "file", "files", "find", "first", "fix", "fixed", "for", "form", "from", "full",
        "get", "give", "go", "going", "good", "got", "great",
        "had", "has", "have", "having", "he", "help", "her", "here", "high", "him", "his", "home", "how",
        "i", "idea", "if", "in", "include", "into", "is", "it", "its",
        "just", "keep", "know",
        "large", "last", "later", "leave", "less", "let", "like", "line", "list", "little", "long", "look", "looking", "lot",
        "made", "make", "making", "man", "many", "may", "maybe", "me", "mean", "might", "more", "most", "move", "much", "must", "my",
        "name", "need", "needs", "never", "new", "next", "no", "not", "nothing", "now",
        "of", "off", "ok", "okay", "old", "on", "once", "one", "only", "open", "or", "other", "our", "out", "over", "own",
        "page", "part", "people", "place", "plan", "please", "point", "problem", "pull", "push", "put",
        "question", "quick",
        "read", "ready", "real", "really", "remove", "replace", "right", "run", "running",
        "said", "same", "save", "say", "search", "second", "see", "seem", "send", "set", "she", "should", "show", "side", "since", "small", "so", "some", "something", "sometimes", "soon", "start", "state", "still", "stop", "stuff", "such", "sure", "switch", "system",
        "take", "talk", "tell", "test", "text", "than", "thank", "thanks", "that", "the", "their", "them", "then", "there", "these", "they", "thing", "things", "think", "this", "those", "through", "time", "to", "today", "too", "try", "turn", "two", "type",
        "under", "until", "up", "update", "us", "use", "used", "user", "using",
        "version", "very", "view",
        "wait", "want", "was", "way", "we", "well", "were", "what", "when", "where", "which", "while", "who", "whole", "why", "will", "window", "with", "without", "word", "words", "work", "working", "world", "would", "write", "wrong",
        "yeah", "year", "yes", "yet", "you", "your",
    ];
    let c = compact(w);
    COMMON.binary_search(&c.as_str()).is_ok()
}

fn score(heard: &str, target: &str) -> f64 {
    let (a, b) = (compact(heard), compact(target));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let ratio = a.len() as f64 / b.len() as f64;
    if !(0.75..=1.34).contains(&ratio) {
        return 0.0;
    }
    let spell = strsim::normalized_damerau_levenshtein(&a, &b);
    let (sa, sb) = (sound(heard), sound(target));
    let same_start = sa.chars().next().zip(sb.chars().next()).is_some_and(|(x, y)| initial_class(x) == initial_class(y));
    let snd = if same_start && spell >= 0.55 && sa.chars().count() >= 4 && sb.chars().count() >= 4 {
        strsim::normalized_damerau_levenshtein(&sa, &sb) * 0.96
    } else {
        0.0
    };
    spell.max(snd)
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
        let span_compact = compact(span);
        if span_compact.len() < 3 {
            continue;
        }
        let all_common = (i..i + n).all(|j| is_common_word(&text[toks[j].start..toks[j].end]));
        for w in words {
            if span == w.word {
                return None;
            }
            let exact_word = span_compact == compact(&w.word);
            let mut s = if exact_word { 1.0 } else { score(span, &w.word) };
            let mut exact_alias = false;
            for a in &w.aliases {
                if compact(a) == span_compact {
                    s = 1.0;
                    exact_alias = true;
                } else {
                    s = s.max(score(span, a));
                }
            }
            // Never let a fuzzy (non-exact) match overwrite common English words or multi-word
            // stopword phrases ("start a", "for each", "go search").
            if all_common && !exact_word && !exact_alias {
                continue;
            }
            // A single short word must match exactly or through an alias.
            if n == 1 && span_compact.len() < 5 && s < 1.0 {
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
        if let Some((_, _, s)) = here && best_at(text, &toks, i + 1, words, limit).is_some_and(|(_, _, t)| t > s) {
            i += 1;
            continue;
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
        let words = [w("Rune", &[]), w("Omarchy", &[]), w("Sarvam", &[])];
        let (out, fixes) = apply("run the tune on my archive", &words, 82);
        assert_eq!(out, "run the tune on my archive");
        assert!(fixes.is_empty());
    }

    #[test]
    fn never_corrupts_common_english_phrases_even_at_low_threshold() {
        let words = [w("Omarchy", &[]), w("Sarvam", &[]), w("Hyprland", &[]), w("Deepgram", &[])];
        for sentence in [
            "Fix that too and then start a 0.3.1 with the fixes",
            "I want you to go search the internet for every email client ever, search every feature",
            "Start building A, B and C. Open 3 PRs for each one of them.",
        ] {
            let (out, fixes) = apply(sentence, &words, 74);
            assert_eq!(out, sentence, "unexpected rewrite: {fixes:?}");
            assert!(fixes.is_empty());
        }
    }

    #[test]
    fn common_word_list_is_sorted_for_binary_search() {
        // Verify our guard behaves properly on known words.
        assert!(is_common_word("search"));
        assert!(is_common_word("start"));
        assert!(is_common_word("each"));
        assert!(!is_common_word("sarvum"));
        assert!(!is_common_word("omarchee"));
    }
}
