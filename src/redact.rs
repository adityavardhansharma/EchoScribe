//! Masks sensitive strings before text goes to a cleanup or assistant model, and puts them
//! back afterwards: card numbers (Luhn-checked), one-time codes said after "code", "OTP" or
//! "PIN", and things that look like API keys or tokens.

pub struct Masked {
    pub text: String,
    pub map: Vec<(String, String)>,
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0;
    for (i, c) in digits.chars().rev().enumerate() {
        let mut d = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

fn looks_like_key(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
    let prefixed = ["sk-", "sk_", "ghp_", "gho_", "xoxb-", "xoxp-", "AIza", "glpat-", "pk_", "rk_"].iter().any(|p| w.starts_with(p));
    let long = w.len() >= 24 && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic());
    (prefixed && w.len() >= 12) || long
}

pub fn mask(text: &str) -> Masked {
    let mut map: Vec<(String, String)> = Vec::new();
    let mut out = String::new();
    let words: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        let bare = w.trim();
        // Card numbers: 13–19 digits across up to five groups.
        let mut digits = String::new();
        let mut j = i;
        while j < words.len() && j < i + 5 {
            let t = words[j].trim().trim_end_matches([',', '.']);
            if t.chars().all(|c| c.is_ascii_digit() || c == '-') && !t.is_empty() {
                digits.extend(t.chars().filter(char::is_ascii_digit));
                j += 1;
                if (13..=19).contains(&digits.len()) && luhn(&digits) {
                    break;
                }
            } else {
                break;
            }
        }
        if (13..=19).contains(&digits.len()) && luhn(&digits) {
            let key = format!("[[CARD{}]]", map.len() + 1);
            let original: String = words[i..j].concat();
            let trailing_ws: String = original.chars().rev().take_while(|c| c.is_whitespace()).collect();
            map.push((key.clone(), original.trim_end().to_string()));
            out.push_str(&key);
            out.push_str(&trailing_ws);
            i = j;
            continue;
        }
        let prev: String = words[i.saturating_sub(3)..i].concat().to_lowercase();
        let code = bare.trim_end_matches([',', '.']);
        let is_otp = (4..=8).contains(&code.len()) && code.chars().all(|c| c.is_ascii_digit()) && ["code", "otp", "pin", "verification"].iter().any(|k| prev.contains(k));
        if is_otp || looks_like_key(bare) {
            let key = format!("[[SECRET{}]]", map.len() + 1);
            let core = if is_otp { code.to_string() } else { bare.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_').to_string() };
            map.push((key.clone(), core.clone()));
            out.push_str(&w.replacen(&core, &key, 1));
            i += 1;
            continue;
        }
        out.push_str(w);
        i += 1;
    }
    Masked { text: out, map }
}

pub fn unmask(text: &str, map: &[(String, String)]) -> String {
    let mut t = text.to_string();
    for (k, v) in map {
        t = t.replace(k, v);
    }
    t
}

#[cfg(test)]
mod tests {
    #[test]
    fn masks_and_restores() {
        let m = super::mask("my card is 4242 4242 4242 4242 and the code is 492817, key sk-abc123def456ghi789");
        assert!(!m.text.contains("4242"));
        assert!(!m.text.contains("492817"));
        assert!(!m.text.contains("sk-abc"));
        assert_eq!(super::unmask(&m.text, &m.map), "my card is 4242 4242 4242 4242 and the code is 492817, key sk-abc123def456ghi789");
    }
}
