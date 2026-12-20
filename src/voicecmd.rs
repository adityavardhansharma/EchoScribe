//! Spoken commands inside a dictation: "delete that", "press enter", "make that more formal",
//! "run deploy". A whole utterance that is a command runs it instead of typing; a trailing
//! key command ("… press enter") types the rest and then presses the key.

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceCmd {
    /// Delete the last dictation.
    Undo,
    /// Press a key: `Return`, `Tab`, `Escape`, `End`, `Home`.
    Key(&'static str),
    /// Select the last dictation.
    SelectLast,
    /// Apply an instruction to the last dictation.
    EditLast(String),
    /// Run a macro by its phrase.
    Macro(String),
    /// Read the selection aloud.
    Speak,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '\'').collect::<String>().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key_of(phrase: &str) -> Option<&'static str> {
    Some(match phrase {
        "enter" | "return" => "Return",
        "tab" => "Tab",
        "escape" => "Escape",
        _ => return None,
    })
}

/// A whole utterance that is a command. `macro_phrases` are normalized phrases of configured
/// macros: "run <phrase>" only triggers a macro when it matches a configured one, so normal
/// sentences like "run the benchmarks" are dictated instead of failing.
pub fn parse(utterance: &str, macro_phrases: &[String]) -> Option<VoiceCmd> {
    let n = norm(utterance);
    match n.as_str() {
        "delete that" | "scratch that" | "undo that" | "undo" | "remove that" => return Some(VoiceCmd::Undo),
        "select that" | "select last" | "select the last one" => return Some(VoiceCmd::SelectLast),
        "go to end" | "go to the end" => return Some(VoiceCmd::Key("End")),
        "go to start" | "go to the start" | "go to beginning" => return Some(VoiceCmd::Key("Home")),
        "read that" | "read this" | "read it" | "read aloud" => return Some(VoiceCmd::Speak),
        _ => {}
    }
    if let Some(k) = n.strip_prefix("press ").and_then(key_of) {
        return Some(VoiceCmd::Key(k));
    }
    for p in ["make that ", "change that to ", "turn that into ", "rewrite that "] {
        if let Some(rest) = n.strip_prefix(p) && !rest.is_empty() {
            let verb = if p.starts_with("make") { format!("make it {rest}") } else { rest.to_string() };
            return Some(VoiceCmd::EditLast(verb));
        }
    }
    if let Some(rest) = n.strip_prefix("macro ") && !rest.is_empty() {
        return Some(VoiceCmd::Macro(rest.to_string()));
    }
    if let Some(rest) = n.strip_prefix("run ") && !rest.is_empty() && macro_phrases.iter().any(|m| norm(m) == rest) {
        return Some(VoiceCmd::Macro(rest.to_string()));
    }
    None
}

/// Byte-index-safe ASCII case-insensitive suffix strip.
fn strip_suffix_ascii_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    if s.len() < suffix.len() {
        return None;
    }
    let idx = s.len() - suffix.len();
    if s.is_char_boundary(idx) && s.as_bytes()[idx..].eq_ignore_ascii_case(suffix.as_bytes()) {
        Some(&s[..idx])
    } else {
        None
    }
}

/// "… press enter" at the end: the text before it and the key.
pub fn trailing_key(text: &str) -> (String, Option<&'static str>) {
    let t = text.trim_end().trim_end_matches(['.', '!']);
    for (phrase, key) in [("press enter", "Return"), ("press return", "Return"), ("press tab", "Tab")] {
        if let Some(head) = strip_suffix_ascii_ci(t, phrase) && !head.is_empty() && !head.ends_with(char::is_alphanumeric) {
            let cut = head.trim_end().trim_end_matches(',').trim_end();
            return (cut.to_string(), Some(key));
        }
    }
    (text.to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let macros = vec!["deploy staging".to_string()];
        assert_eq!(parse("Delete that.", &macros), Some(VoiceCmd::Undo));
        assert_eq!(parse("press Enter", &macros), Some(VoiceCmd::Key("Return")));
        assert_eq!(parse("Make that more formal.", &macros), Some(VoiceCmd::EditLast("make it more formal".into())));
        assert_eq!(parse("run deploy staging", &macros), Some(VoiceCmd::Macro("deploy staging".into())));
        // Normal sentences starting with "run" or "make it" must NOT be hijacked.
        assert_eq!(parse("run the benchmarks and check RAM", &macros), None);
        assert_eq!(parse("make it faster and cleaner", &macros), None);
        assert_eq!(parse("I'll make that call tomorrow", &macros), None);
        assert_eq!(trailing_key("ship it, press enter."), ("ship it".to_string(), Some("Return")));
        // Unicode text must never panic.
        assert_eq!(trailing_key("İletişim, press enter."), ("İletişim".to_string(), Some("Return")));
    }
}
