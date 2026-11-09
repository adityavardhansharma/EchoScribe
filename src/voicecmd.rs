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

/// A whole utterance that is a command.
pub fn parse(utterance: &str) -> Option<VoiceCmd> {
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
    for p in ["make that ", "make it ", "change that to ", "turn that into ", "command "] {
        if let Some(rest) = n.strip_prefix(p) {
            if !rest.is_empty() {
                let verb = if p.starts_with("make") { format!("make it {rest}") } else { rest.to_string() };
                return Some(VoiceCmd::EditLast(verb));
            }
        }
    }
    for p in ["run ", "macro "] {
        if let Some(rest) = n.strip_prefix(p) {
            if !rest.is_empty() {
                return Some(VoiceCmd::Macro(rest.to_string()));
            }
        }
    }
    None
}

/// "… press enter" at the end: the text before it and the key.
pub fn trailing_key(text: &str) -> (String, Option<&'static str>) {
    let t = text.trim_end().trim_end_matches(['.', '!']);
    let lower = t.to_lowercase();
    for (phrase, key) in [("press enter", "Return"), ("press return", "Return"), ("press tab", "Tab")] {
        if lower.ends_with(phrase) && lower.len() > phrase.len() {
            let cut = t[..t.len() - phrase.len()].trim_end().trim_end_matches(',').trim_end();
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
        assert_eq!(parse("Delete that."), Some(VoiceCmd::Undo));
        assert_eq!(parse("press Enter"), Some(VoiceCmd::Key("Return")));
        assert_eq!(parse("Make that more formal."), Some(VoiceCmd::EditLast("make it more formal".into())));
        assert_eq!(parse("run deploy staging"), Some(VoiceCmd::Macro("deploy staging".into())));
        assert_eq!(parse("I'll make that call tomorrow"), None);
        assert_eq!(trailing_key("ship it, press enter."), ("ship it".to_string(), Some("Return")));
    }
}
