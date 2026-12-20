//! The deterministic pass over a transcript, before any cleanup model sees it, so it works with
//! cleanup off, offline, and the same way every time:
//! - phantom phrases a transcriber invents in silence ("Thank you.", "Thanks for watching!");
//! - spoken punctuation and layout ("comma", "new paragraph", "open quote");
//! - backtracking ("scratch that", "at 2 pm, actually 3 pm");
//! - numbers, times, money, percentages and digit runs ("twenty three" → 23, "nine eight
//!   double seven" → 9877);
//! - emails and web addresses ("ravi at echo dot dev" → ravi@echo.dev);
//! - spelling mode ("spell r a v i", "spell romeo alpha victor india");
//! - code mode: casing commands ("camel case user id" → userId) and symbol words.

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub phantom: bool,
    /// Only drop short conversational phrases ("Thank you", "Bye") on Whisper models where
    /// silence commonly hallucinates them; always drop YouTube outros ("Thanks for watching").
    pub whisper_phantoms: bool,
    pub punctuation: bool,
    pub backtrack: bool,
    pub numbers: bool,
    pub addresses: bool,
    pub spelling: bool,
    pub code: bool,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { phantom: true, whisper_phantoms: false, punctuation: true, backtrack: true, numbers: true, addresses: true, spelling: true, code: false }
    }
}

/// What the pass did, besides the text.
#[derive(Debug, Default, PartialEq)]
pub struct Formatted {
    pub text: String,
    /// Words spelled out letter by letter: worth adding to the dictionary.
    pub spelled: Vec<String>,
}

pub fn apply(text: &str, o: &Opts) -> Formatted {
    let mut t = text.trim().to_string();
    if o.phantom {
        t = phantom_with(&t, o.whisper_phantoms);
    }
    if t.is_empty() {
        return Formatted::default();
    }
    let mut spelled = Vec::new();
    let mut words = tokens(&t);
    if o.spelling {
        words = spell(words, &mut spelled);
    }
    if o.code {
        words = casing(words);
        words = code_symbols(words);
    }
    if o.numbers {
        words = numbers(words, o.code);
    }
    if o.addresses {
        words = addresses(words);
    }
    if o.punctuation {
        words = punctuation(words);
    }
    let mut out = join(&words);
    if o.backtrack {
        out = backtrack(&out);
    }
    if o.punctuation {
        out = tidy(&out, !o.code);
    }
    Formatted { text: out, spelled }
}

// ---------------------------------------------------------------- phantoms

/// Video-outro hallucinations that never belong in real dictation.
const ALWAYS_PHANTOMS: [&str; 9] = [
    "thanks for watching",
    "thank you for watching",
    "thanks for watching and see you next time",
    "please subscribe",
    "subscribe to my channel",
    "like and subscribe",
    "subtitles by the amaraorg community",
    "transcribed by",
    "music",
];

/// Phrases Whisper commonly hallucinates in silence, but real people actually say on
/// non-Whisper models like Deepgram/Sarvam.
const WHISPER_ONLY_PHANTOMS: [&str; 5] = ["thank you", "thank you very much", "bye", "goodbye", "you"];

fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Drops a whole-clip phantom, and a phantom last sentence after real speech.
pub fn phantom(text: &str) -> String {
    phantom_with(text, true)
}

pub fn phantom_with(text: &str, include_whisper_short: bool) -> String {
    let t = text.trim();
    let b = bare(t);
    if b.is_empty()
        || ALWAYS_PHANTOMS.contains(&b.as_str())
        || (include_whisper_short && WHISPER_ONLY_PHANTOMS.contains(&b.as_str()))
        || b.starts_with("subtitles by")
    {
        return String::new();
    }
    // The last sentence only, and only the video-outro kind: "thank you" can be meant.
    let cut = t.trim_end_matches(['.', '!', ' ']).rfind(['.', '!', '?']);
    if let Some(i) = cut {
        let last = bare(&t[i + 1..]);
        if ["thanks for watching", "thank you for watching", "please subscribe", "like and subscribe", "subscribe to my channel"].contains(&last.as_str()) {
            return t[..=i].trim().to_string();
        }
    }
    t.to_string()
}

// ---------------------------------------------------------------- tokens

/// Words with their trailing punctuation kept separate, so "comma," and "comma" match alike.
#[derive(Clone, Debug, PartialEq)]
struct Tok {
    w: String,
    /// Punctuation the transcriber attached after the word.
    tail: String,
    /// Glue to the previous token: no space before it.
    glue: bool,
}

fn tokens(t: &str) -> Vec<Tok> {
    t.split(' ')
        .filter(|s| !s.is_empty())
        .flat_map(|raw| {
            // Keep newlines a transcriber produced as their own tokens.
            let mut v = Vec::new();
            for (i, part) in raw.split('\n').enumerate() {
                if i > 0 {
                    v.push(Tok { w: "\n".into(), tail: String::new(), glue: true });
                }
                if part.is_empty() {
                    continue;
                }
                let end = part.trim_end_matches([',', '.', '!', '?', ';', ':']);
                v.push(Tok { w: end.to_string(), tail: part[end.len()..].to_string(), glue: false });
            }
            v
        })
        .filter(|t| !t.w.is_empty() || !t.tail.is_empty())
        .collect()
}

fn low(t: &Tok) -> String {
    t.w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

fn join(v: &[Tok]) -> String {
    let mut s = String::new();
    for t in v {
        if !s.is_empty() && !t.glue && !s.ends_with('\n') && t.w != "\n" {
            s.push(' ');
        }
        s.push_str(&t.w);
        s.push_str(&t.tail);
    }
    s
}

// ---------------------------------------------------------------- spoken punctuation

/// (spoken words, written, attaches to the previous word, the next word attaches to it).
const MARKS: [(&str, &str, bool, bool); 24] = [
    ("new paragraph", "\n\n", true, true),
    ("next paragraph", "\n\n", true, true),
    ("new line", "\n", true, true),
    ("next line", "\n", true, true),
    ("question mark", "?", true, false),
    ("exclamation mark", "!", true, false),
    ("exclamation point", "!", true, false),
    ("full stop", ".", true, false),
    ("semicolon", ";", true, false),
    ("semi colon", ";", true, false),
    ("comma", ",", true, false),
    ("ellipsis", "…", true, false),
    ("dot dot dot", "…", true, false),
    ("open quote", "\"", false, true),
    ("close quote", "\"", true, false),
    ("end quote", "\"", true, false),
    ("unquote", "\"", true, false),
    ("open paren", "(", false, true),
    ("open parenthesis", "(", false, true),
    ("close paren", ")", true, false),
    ("close parenthesis", ")", true, false),
    ("open bracket", "[", false, true),
    ("close bracket", "]", true, false),
    ("em dash", " —", true, false),
];

fn matches_at(v: &[Tok], i: usize, phrase: &str) -> Option<usize> {
    let parts: Vec<&str> = phrase.split(' ').collect();
    if i + parts.len() > v.len() {
        return None;
    }
    for (k, p) in parts.iter().enumerate() {
        if low(&v[i + k]) != *p {
            return None;
        }
        // Words of one command can't be split by the transcriber's own punctuation.
        if k + 1 < parts.len() && !v[i + k].tail.is_empty() {
            return None;
        }
    }
    Some(parts.len())
}

fn punctuation(v: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut glue_next = false;
    let mut i = 0;
    while i < v.len() {
        let hit = MARKS.iter().find_map(|(p, w, before, after)| matches_at(&v, i, p).map(|n| (n, *w, *before, *after)));
        // "period" and "colon" are also ordinary words; only the last word of a clip, or
        // right before a layout command, is the mark.
        let soft = ["period", "colon"].iter().find_map(|p| {
            matches_at(&v, i, p).filter(|_| i + 1 == v.len() || matches_at(&v, i + 1, "new line").is_some() || matches_at(&v, i + 1, "new paragraph").is_some()).map(|n| (n, if *p == "period" { "." } else { ":" }, true, false))
        });
        if let Some((n, w, before, after)) = hit.or(soft) {
            if before {
                if let Some(prev) = out.last_mut() {
                    // The transcriber's own comma or period before "comma" is replaced.
                    prev.tail = prev.tail.trim_end_matches([',', '.']).to_string();
                    prev.tail.push_str(w);
                } else {
                    out.push(Tok { w: w.trim_start().to_string(), tail: String::new(), glue: false });
                }
            } else {
                out.push(Tok { w: w.to_string(), tail: String::new(), glue: glue_next });
            }
            glue_next = after;
            // Keep what the transcriber put after the command word (it ends a sentence).
            let tail = &v[i + n - 1].tail;
            if !tail.is_empty() && !tail.starts_with(',') && let Some(prev) = out.last_mut() && !prev.tail.ends_with(['.', '?', '!']) && w != "\n" && w != "\n\n" {
                prev.tail.push_str(tail.trim_start_matches(','));
            }
            i += n;
            continue;
        }
        let mut t = v[i].clone();
        t.glue = t.glue || glue_next;
        glue_next = false;
        out.push(t);
        i += 1;
    }
    out
}

/// Spacing and capitals after the marks: none before , . ? !, a capital after a sentence or
/// a line break, no spaces around line breaks.
fn tidy(s: &str, cap_start: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap = cap_start;
    // A sentence mark only ends a sentence once whitespace follows ("ravi.sharma" doesn't).
    let mut pending = false;
    for (n, line) in s.split('\n').enumerate() {
        if n > 0 {
            out = out.trim_end_matches(' ').to_string();
            out.push('\n');
            cap = true;
        }
        let line = line.trim_start();
        let mut prev = ' ';
        for c in line.chars() {
            if cap && c.is_alphabetic() {
                out.extend(c.to_uppercase());
                cap = false;
            } else {
                out.push(c);
                if !c.is_whitespace() && c != '"' && c != '(' {
                    cap = false;
                }
            }
            if pending && c.is_whitespace() {
                cap = true;
            }
            pending = matches!(c, '.' | '?' | '!') && prev != '.';
            prev = c;
        }
    }
    let mut t = out.replace(" ,", ",").replace(" .", ".").replace(" ?", "?").replace(" !", "!").replace(" ;", ";").replace(" :", ":").replace("( ", "(").replace(" )", ")");
    while t.contains("  ") {
        t = t.replace("  ", " ");
    }
    t.trim().to_string()
}

// ---------------------------------------------------------------- backtracking

fn is_numberish(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != ':');
    w.chars().next().is_some_and(|c| c.is_ascii_digit()) || ["am", "pm"].contains(&w.to_lowercase().as_str())
}

/// Byte-index-safe ASCII case-insensitive substring search (never panics on multi-byte Unicode).
fn find_ascii_ci(hay: &str, needle: &str) -> Option<usize> {
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return None;
    }
    for i in 0..=hb.len() - nb.len() {
        if hay.is_char_boundary(i) && hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return Some(i);
        }
    }
    None
}

/// "scratch that" drops the sentence before it; "2 pm, actually 3 pm" keeps only the new value.
pub fn backtrack(s: &str) -> String {
    let mut t = s.to_string();
    for cue in ["scratch that", "strike that", "cancel that"] {
        while let Some(i) = find_ascii_ci(&t, cue) {
            let before = t[..i].trim_end().trim_end_matches([',', ' ']);
            // Back to the end of the previous sentence (or the start).
            let start = before.trim_end_matches(['.', '!', '?']).rfind(['.', '!', '?', '\n']).map(|k| k + 1).unwrap_or(0);
            let after = t[i + cue.len()..].trim_start_matches(['.', ',', '!', ' ']);
            let head = t[..start].trim_end();
            t = if head.is_empty() { after.to_string() } else { format!("{head} {after}") };
        }
    }
    // "at 2 pm, actually 3 pm" / "no wait 3 pm" / "sorry, 3 pm" / "I mean 3 pm".
    for cue in [", actually ", " actually, ", ", no wait ", ", sorry ", ", sorry, ", ", i mean ", " no, "] {
        let Some(i) = find_ascii_ci(&t, cue) else { continue };
        let new: Vec<&str> = t[i + cue.len()..].split_whitespace().collect();
        let old: Vec<&str> = t[..i].split_whitespace().collect();
        let n_new = new.iter().take_while(|w| is_numberish(w)).count();
        if n_new == 0 {
            continue;
        }
        // The last number-like run before the cue is what's being corrected.
        let Some(end) = old.iter().rposition(|w| is_numberish(w)) else { continue };
        let mut start = end;
        while start > 0 && is_numberish(old[start - 1]) {
            start -= 1;
        }
        let punct: String = old[end].chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<String>().chars().rev().collect();
        let mut rebuilt: Vec<String> = old[..start].iter().map(|s| s.to_string()).collect();
        let repl: Vec<String> = new[..n_new].iter().map(|w| w.to_string()).collect();
        let ended = repl.last().is_some_and(|w| w.ends_with(['.', '!', '?', ',']));
        rebuilt.extend(repl);
        if let Some(last) = rebuilt.last_mut() && !ended {
            last.push_str(&punct);
        }
        rebuilt.extend(old[end + 1..].iter().map(|s| s.to_string()));
        rebuilt.extend(new[n_new..].iter().map(|s| s.to_string()));
        t = rebuilt.join(" ");
        break;
    }
    t
}

// ---------------------------------------------------------------- numbers

fn unit(w: &str) -> Option<u64> {
    Some(match w {
        "zero" | "oh" => 0,
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        _ => return None,
    })
}

fn tens(w: &str) -> Option<u64> {
    Some(match w {
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

fn scale(w: &str) -> Option<u64> {
    Some(match w {
        "hundred" => 100,
        "thousand" => 1_000,
        "lakh" | "lakhs" => 100_000,
        "million" => 1_000_000,
        "crore" | "crores" => 10_000_000,
        "billion" => 1_000_000_000,
        _ => return None,
    })
}

fn numword(w: &str) -> bool {
    w != "oh" && (unit(w).is_some() || tens(w).is_some() || scale(w).is_some())
}

/// Parses number words from `v[i..]`; returns (value, words used). "oh" only counts inside a
/// digit run.
fn parse_number(v: &[Tok], i: usize) -> Option<(u64, usize)> {
    let (mut total, mut current, mut n) = (0u64, 0u64, 0usize);
    let mut seen = false;
    while i + n < v.len() {
        let w = low(&v[i + n]);
        if let Some(u) = unit(&w).filter(|_| w != "oh") {
            // "twenty three" continues; "three four" is a digit run, not 7.
            if seen && current % 10 != 0 {
                break;
            }
            if seen && current >= 10 && current % 10 == 0 && u >= 10 {
                break;
            }
            current += u;
        } else if let Some(t) = tens(&w) {
            if seen && current % 100 != 0 {
                break;
            }
            current += t;
        } else if let Some(s) = scale(&w) {
            if !seen {
                return None;
            }
            if s == 100 {
                current = current.max(1) * 100;
            } else {
                total += current.max(1) * s;
                current = 0;
            }
        } else if w == "and" && seen && i + n + 1 < v.len() && numword(&low(&v[i + n + 1])) && (current >= 100 || total > 0) {
            // "one hundred and five".
        } else {
            break;
        }
        seen = true;
        let stop = !v[i + n].tail.is_empty();
        n += 1;
        if stop {
            break;
        }
    }
    (seen && n > 0).then_some((total + current, n))
}

fn digit(w: &str) -> Option<char> {
    match w {
        "zero" | "oh" | "o" => Some('0'),
        _ => unit(w).filter(|u| *u < 10).map(|u| char::from(b'0' + u as u8)),
    }
}

/// A run of single digits ("nine eight double seven oh one") as one digit string.
fn digit_run(v: &[Tok], i: usize) -> Option<(String, usize)> {
    let mut s = String::new();
    let mut n = 0;
    while i + n < v.len() {
        let w = low(&v[i + n]);
        if (w == "double" || w == "triple") && i + n + 1 < v.len() && let Some(d) = digit(&low(&v[i + n + 1])) {
            s.extend(std::iter::repeat_n(d, if w == "double" { 2 } else { 3 }));
            let stop = !v[i + n + 1].tail.is_empty();
            n += 2;
            if stop {
                break;
            }
            continue;
        }
        match digit(&w) {
            Some(d) => s.push(d),
            None => break,
        }
        let stop = !v[i + n].tail.is_empty();
        n += 1;
        if stop {
            break;
        }
    }
    (s.len() >= 4).then_some((s, n))
}

fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    if n < 10_000 {
        return s;
    }
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn numbers(v: Vec<Tok>, always: bool) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        
        if let Some((s, n)) = digit_run(&v, i) {
            out.push(Tok { w: s, tail: v[i + n - 1].tail.clone(), glue: v[i].glue });
            i += n;
            continue;
        }
        let Some((value, n)) = parse_number(&v, i) else {
            out.push(v[i].clone());
            i += 1;
            continue;
        };
        let mut used = n;
        let mut text = group_thousands(value);
        // Decimals: "four point five".
        if i + used + 1 < v.len() && low(&v[i + used]) == "point" && v[i + used - 1].tail.is_empty() {
            let mut frac = String::new();
            let mut k = i + used + 1;
            while k < v.len() {
                match digit(&low(&v[k])) {
                    Some(d) => frac.push(d),
                    None => break,
                }
                k += 1;
                if !v[k - 1].tail.is_empty() {
                    break;
                }
            }
            if !frac.is_empty() {
                text = format!("{value}.{frac}");
                used = k - i;
            }
        }
        let next = v.get(i + used).map(low).unwrap_or_default();
        let after = v.get(i + used + 1).map(low).unwrap_or_default();
        let tail_at = |k: usize| v[i + k - 1].tail.clone();
        // Times: "three thirty pm", "ten pm", "seven o'clock".
        let ampm = |s: &str| matches!(s, "am" | "pm" | "a.m" | "p.m");
        if value <= 12 && text.chars().all(|c| c.is_ascii_digit()) {
            if ampm(&next) {
                out.push(Tok { w: format!("{text} {}", if next.starts_with('a') { "AM" } else { "PM" }), tail: v[i + used].tail.trim_start_matches('.').to_string(), glue: v[i].glue });
                i += used + 1;
                continue;
            }
            if let Some((mins, m)) = parse_number(&v, i + used).filter(|(m, _)| (10..60).contains(m) || *m == 0) {
                let after_min = v.get(i + used + m).map(low).unwrap_or_default();
                if ampm(&after_min) {
                    out.push(Tok { w: format!("{text}:{mins:02} {}", if after_min.starts_with('a') { "AM" } else { "PM" }), tail: v[i + used + m].tail.trim_start_matches('.').to_string(), glue: v[i].glue });
                    i += used + m + 1;
                    continue;
                }
            }
            if next == "o'clock" || (next == "o" && after == "clock") {
                out.push(Tok { w: format!("{text}:00"), tail: v[i + used + if next == "o" { 1 } else { 0 }].tail.clone(), glue: v[i].glue });
                i += used + if next == "o" { 2 } else { 1 };
                continue;
            }
        }
        // Units that always take digits.
        let (written, eat) = match next.as_str() {
            "percent" | "per" if next == "percent" || after == "cent" => (format!("{text}%"), if next == "per" { 2 } else { 1 }),
            "dollars" | "dollar" | "bucks" => (format!("${text}"), 1),
            "rupees" | "rupee" | "rs" => (format!("₹{text}"), 1),
            "euros" | "euro" => (format!("€{text}"), 1),
            "pounds" if false => (text.clone(), 0),
            _ => (text.clone(), 0),
        };
        // One to nine alone stay words in prose ("two options"), unless a unit or a label
        // ("version", "number", "step") asks for a digit.
        let label = out.last().map(low).is_some_and(|p| ["version", "number", "no", "step", "page", "room", "chapter", "level", "v", "option", "line", "item", "issue", "pr"].contains(&p.as_str()));
        if eat == 0 && value < 10 && used == 1 && !label && !always {
            out.push(v[i].clone());
            i += 1;
            continue;
        }
        let tail = if eat > 0 { v[i + used + eat - 1].tail.clone() } else { tail_at(used) };
        out.push(Tok { w: written, tail, glue: v[i].glue });
        i += used + eat;
    }
    out
}

// ---------------------------------------------------------------- emails and addresses

const TLDS: [&str; 22] = ["com", "in", "org", "net", "io", "ai", "dev", "co", "edu", "gov", "me", "app", "uk", "us", "so", "sh", "xyz", "tech", "info", "biz", "ly", "gg"];

/// "ravi dot sharma at echo dot dev" → "ravi.sharma@echo.dev"; "github dot com slash rune" →
/// "github.com/rune".
fn addresses(v: Vec<Tok>) -> Vec<Tok> {
    let sym = |w: &str| -> Option<&'static str> {
        Some(match w {
            "dot" => ".",
            "at" => "@",
            "underscore" => "_",
            "dash" | "hyphen" => "-",
            "slash" | "forward slash" => "/",
            "colon" => ":",
            _ => return None,
        })
    };
    // Find spans like  a (sym b)+  that end in a TLD after "dot".
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        let mut best: Option<(usize, String)> = None;
        // Look ahead up to 12 tokens for "dot <tld>".
        let mut parts = vec![low(&v[i])];
        let mut k = i + 1;
        let mut has_at = false;
        while k + 1 < v.len() && k - i < 16 && v[k - 1].tail.is_empty() {
            let s = low(&v[k]);
            let Some(sy) = sym(&s) else { break };
            let nxt = low(&v[k + 1]);
            if nxt.is_empty() || sym(&nxt).is_some() {
                break;
            }
            if sy == "@" {
                if has_at {
                    break;
                }
                has_at = true;
            }
            parts.push(sy.to_string());
            parts.push(nxt.clone());
            k += 2;
            if sy == "." && TLDS.contains(&nxt.as_str()) {
                best = Some((k, parts.concat()));
            }
            if sy == "/" && best.is_some() {
                best = Some((k, parts.concat()));
            }
        }
        // Without an "@", "www dot x dot com" and "x dot com" still read as addresses.
        if let Some((end, s)) = best.filter(|(_, s)| s.contains('.') && (s.contains('@') || s.matches('.').count() >= 1)) {
            let first = &v[i];
            if !(parts[0] == "the" || parts[0] == "a") {
                out.push(Tok { w: s, tail: v[end - 1].tail.clone(), glue: first.glue });
                i = end;
                continue;
            }
        }
        out.push(v[i].clone());
        i += 1;
    }
    out
}

// ---------------------------------------------------------------- spelling

const NATO: [(&str, char); 27] = [
    ("alpha", 'a'),
    ("alfa", 'a'),
    ("bravo", 'b'),
    ("charlie", 'c'),
    ("delta", 'd'),
    ("echo", 'e'),
    ("foxtrot", 'f'),
    ("golf", 'g'),
    ("hotel", 'h'),
    ("india", 'i'),
    ("juliet", 'j'),
    ("juliett", 'j'),
    ("kilo", 'k'),
    ("lima", 'l'),
    ("mike", 'm'),
    ("november", 'n'),
    ("oscar", 'o'),
    ("papa", 'p'),
    ("quebec", 'q'),
    ("romeo", 'r'),
    ("sierra", 's'),
    ("tango", 't'),
    ("uniform", 'u'),
    ("victor", 'v'),
    ("whiskey", 'w'),
    ("xray", 'x'),
    ("yankee", 'y'),
];

fn letter(w: &str) -> Option<char> {
    let w = w.trim_end_matches('.');
    if w.chars().count() == 1 {
        return w.chars().next().filter(|c| c.is_alphanumeric()).map(|c| c.to_ascii_lowercase());
    }
    if w == "zulu" {
        return Some('z');
    }
    if w == "x-ray" {
        return Some('x');
    }
    if let Some((_, c)) = NATO.iter().find(|(n, _)| *n == w) {
        return Some(*c);
    }
    // "b as in boy" is handled by the caller; "dee", "bee"… are too ambiguous.
    unit(w).filter(|u| *u < 10).map(|u| char::from(b'0' + u as u8))
}

/// "spell r a v i" → "ravi", "spelled capital r a v i" → "Ravi"; letters can also arrive as
/// "R-A-V-I" or "R.A.V.I." from the transcriber.
fn spell(v: Vec<Tok>, spelled: &mut Vec<String>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        let w = low(&v[i]);
        let trigger = matches!(w.as_str(), "spell" | "spelled" | "spelling" | "spelt") && v[i].tail.is_empty();
        if trigger {
            let mut s = String::new();
            let mut k = i + 1;
            let mut cap_next = false;
            while k < v.len() {
                let raw = v[k].w.as_str();
                let t = low(&v[k]);
                if t == "capital" || t == "uppercase" {
                    cap_next = true;
                    k += 1;
                    continue;
                }
                // "R-A-V-I", "R.A.V.I"
                let dashed: Vec<&str> = raw.split(['-', '.']).filter(|p| !p.is_empty()).collect();
                if dashed.len() >= 2 && dashed.iter().all(|p| p.chars().count() == 1) {
                    s.extend(dashed.iter().flat_map(|p| p.chars()).map(|c| c.to_ascii_lowercase()));
                    k += 1;
                    if !v[k - 1].tail.is_empty() {
                        break;
                    }
                    continue;
                }
                let Some(mut c) = letter(&t) else { break };
                // "b as in boy"
                if k + 3 < v.len() + 1 && v.get(k + 1).map(low).as_deref() == Some("as") && v.get(k + 2).map(low).as_deref() == Some("in") {
                    k += 3;
                }
                if cap_next {
                    c = c.to_ascii_uppercase();
                    cap_next = false;
                }
                s.push(c);
                k += 1;
                if !v[k - 1].tail.is_empty() {
                    break;
                }
            }
            if s.chars().count() >= 2 {
                // Exactly as spelled: capitals only where you said "capital" (usernames and
                // handles are often lower case).
                spelled.push(s.clone());
                out.push(Tok { w: s, tail: v[k - 1].tail.clone(), glue: v[i].glue });
                i = k;
                continue;
            }
        }
        out.push(v[i].clone());
        i += 1;
    }
    out
}

// ---------------------------------------------------------------- code mode

const STOP: [&str; 22] = ["the", "a", "an", "to", "in", "and", "is", "of", "for", "with", "then", "equals", "on", "from", "into", "as", "at", "by", "or", "if", "that", "which"];

/// "camel case user id" → userId, "snake case max retries" → max_retries, "pascal case",
/// "kebab case", "constant case", "all caps", "dot case", "path case".
fn casing(v: Vec<Tok>) -> Vec<Tok> {
    let styles = ["camel case", "snake case", "kebab case", "pascal case", "constant case", "screaming snake", "all caps", "dot case", "path case", "title case"];
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        let hit = styles.iter().find_map(|s| matches_at(&v, i, s).map(|n| (*s, n)));
        let Some((style, n)) = hit else {
            out.push(v[i].clone());
            i += 1;
            continue;
        };
        let mut k = i + n;
        let mut parts: Vec<String> = Vec::new();
        while k < v.len() && parts.len() < 6 {
            let w = low(&v[k]);
            if w.is_empty() || STOP.contains(&w.as_str()) || styles.iter().any(|s| matches_at(&v, k, s).is_some()) {
                break;
            }
            parts.push(w);
            k += 1;
            if !v[k - 1].tail.is_empty() {
                break;
            }
        }
        if parts.is_empty() {
            out.push(v[i].clone());
            i += 1;
            continue;
        }
        let cap = |s: &str| {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        };
        let word = match style {
            "camel case" => parts.iter().enumerate().map(|(j, p)| if j == 0 { p.clone() } else { cap(p) }).collect(),
            "pascal case" => parts.iter().map(|p| cap(p)).collect(),
            "snake case" => parts.join("_"),
            "kebab case" => parts.join("-"),
            "dot case" => parts.join("."),
            "path case" => parts.join("/"),
            "title case" => parts.iter().map(|p| cap(p)).collect::<Vec<_>>().join(" "),
            "all caps" => parts.join(" ").to_uppercase(),
            _ => parts.join("_").to_uppercase(),
        };
        out.push(Tok { w: word, tail: v[k - 1].tail.clone(), glue: v[i].glue });
        i = k;
    }
    out
}

/// Unambiguous multi-word symbol phrases for code mode. Everyday words like "hash", "pipe",
/// "equals" and "arrow" are intentionally left alone unless prefixed with "symbol" so prose
/// like "add a hash map with an equals check and pipe the output" is never corrupted.
fn code_symbols(v: Vec<Tok>) -> Vec<Tok> {
    const SYMS: [(&str, &str, bool); 22] = [
        ("triple equals", "===", false),
        ("double equals", "==", false),
        ("not equals", "!=", false),
        ("plus equals", "+=", false),
        ("fat arrow", "=>", false),
        ("thin arrow", "->", false),
        ("double colon", "::", true),
        ("open brace", "{", false),
        ("close brace", "}", false),
        ("open curly", "{", false),
        ("close curly", "}", false),
        ("open angle", "<", true),
        ("close angle", ">", true),
        ("dollar sign", "$", false),
        ("symbol underscore", "_", true),
        ("symbol backtick", "`", true),
        ("symbol hash", "#", false),
        ("symbol pipe", "|", false),
        ("symbol ampersand", "&", false),
        ("symbol tilde", "~", true),
        ("symbol equals", "=", false),
        ("symbol arrow", "->", false),
    ];
    let mut out: Vec<Tok> = Vec::with_capacity(v.len());
    let mut glue_next = false;
    let mut i = 0;
    while i < v.len() {
        if let Some((n, s, tight)) = SYMS.iter().find_map(|(p, s, t)| matches_at(&v, i, p).map(|n| (n, *s, *t))) {
            out.push(Tok { w: s.to_string(), tail: v[i + n - 1].tail.clone(), glue: tight });
            glue_next = tight;
            i += n;
            continue;
        }
        let mut t = v[i].clone();
        t.glue |= glue_next;
        glue_next = false;
        out.push(t);
        i += 1;
    }
    out
}

/// Extra instructions for the cleanup model in code mode.
pub const CODE_PROMPT: &str = "\nCODE MODE: the speaker is dictating into a code editor or terminal, often to an AI coding agent. Keep identifiers, file names, flags, commands and paths literal (\"dash dash force\" → --force, \"dot env\" → .env). Do not turn everyday English words like \"hash\", \"pipe\", \"arrow\" or \"equals\" into symbols unless the context is clearly a literal code expression. Never add a trailing period after a shell command; don't capitalize the first word of a shell command.\n";

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> String {
        apply(s, &Opts::default()).text
    }
    fn code(s: &str) -> String {
        apply(s, &Opts { code: true, ..Opts::default() }).text
    }

    #[test]
    fn phantoms() {
        // Real short replies are kept on non-Whisper models, dropped only on Whisper.
        assert_eq!(f("Thank you."), "Thank you.");
        assert_eq!(apply("Thank you.", &Opts { whisper_phantoms: true, ..Opts::default() }).text, "");
        assert_eq!(f("Thanks for watching!"), "");
        assert_eq!(f("Ship it today. Thanks for watching!"), "Ship it today.");
        assert_eq!(f("Thank you for the review"), "Thank you for the review");
    }

    #[test]
    fn spoken_marks() {
        assert_eq!(f("hello comma how are you question mark"), "Hello, how are you?");
        assert_eq!(f("first point new paragraph second point period"), "First point\n\nSecond point.");
        assert_eq!(f("he said open quote hi close quote"), "He said \"hi\"");
        assert_eq!(f("the trial period is over"), "The trial period is over");
    }

    #[test]
    fn backtracks() {
        assert_eq!(backtrack("Let's meet at 2 PM, actually 3 PM."), "Let's meet at 3 PM.");
        assert_eq!(backtrack("Buy milk. Buy eggs, scratch that. Buy bread."), "Buy milk. Buy bread.");
        // Unicode / multi-byte text must never panic during backtracking.
        assert_eq!(backtrack("İletişim at 2 PM, actually 3 PM."), "İletişim at 3 PM.");
    }

    #[test]
    fn numbers_and_times() {
        assert_eq!(f("we have twenty three tickets"), "We have 23 tickets");
        assert_eq!(f("two options"), "Two options");
        assert_eq!(f("version two is out"), "Version 2 is out");
        assert_eq!(f("meet at three thirty pm"), "Meet at 3:30 PM");
        assert_eq!(f("it grew four point five percent"), "It grew 4.5%");
        assert_eq!(f("call nine eight double seven six five four three two one"), "Call 9877654321");
        assert_eq!(f("one hundred and five people"), "105 people");
        assert_eq!(f("costs fifty dollars"), "Costs $50");
    }

    #[test]
    fn emails_and_urls() {
        assert_eq!(f("mail ravi dot sharma at echo dot dev"), "Mail ravi.sharma@echo.dev");
        assert_eq!(f("open github dot com slash anomalyco"), "Open github.com/anomalyco");
        assert_eq!(f("look at the dot"), "Look at the dot");
    }

    #[test]
    fn spelling() {
        let r = apply("my name is spell r a v i", &Opts::default());
        assert_eq!(r.text, "My name is ravi");
        assert_eq!(r.spelled, vec!["ravi"]);
        assert_eq!(f("spell capital k romeo india"), "Kri");
    }

    #[test]
    fn code_mode() {
        assert_eq!(code("set camel case user id symbol equals five"), "set userId = 5");
        assert_eq!(code("rename snake case max retries"), "rename max_retries");
        assert_eq!(code("x fat arrow y"), "x => y");
        assert_eq!(code("add a hash map with an equals check and pipe the output"), "add a hash map with an equals check and pipe the output");
    }
}
