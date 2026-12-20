//! Markdown → HTML for "rich" pastes (Gmail, Docs), and Markdown → plain text for apps that
//! show the symbols literally. Covers what dictation produces: paragraphs, bullet and numbered
//! lists, **bold**, *italic* and `code`.

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn inline(s: &str) -> String {
    let s = escape(s);
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find(['*', '`']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let (open, tag) = if tail.starts_with("**") { ("**", "strong") } else if tail.starts_with('`') { ("`", "code") } else { ("*", "em") };
        if let Some(end) = tail[open.len()..].find(open) {
            let inner = &tail[open.len()..open.len() + end];
            out.push_str(&format!("<{tag}>{inner}</{tag}>"));
            rest = &tail[open.len() * 2 + end..];
        } else {
            out.push_str(open);
            rest = &tail[open.len()..];
        }
    }
    out.push_str(rest);
    out
}

fn bullet(line: &str) -> Option<&str> {
    let t = line.trim_start();
    t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• "))
}

fn numbered(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    t[digits..].strip_prefix(". ").or_else(|| t[digits..].strip_prefix(") "))
}

pub fn to_html(md: &str) -> String {
    let mut html = String::new();
    let mut list: Option<&str> = None;
    let mut para: Vec<String> = Vec::new();
    let flush = |para: &mut Vec<String>, html: &mut String| {
        if !para.is_empty() {
            html.push_str(&format!("<p>{}</p>", para.join("<br>")));
            para.clear();
        }
    };
    for line in md.lines() {
        let (kind, item) = if let Some(b) = bullet(line) { (Some("ul"), Some(b)) } else if let Some(n) = numbered(line) { (Some("ol"), Some(n)) } else { (None, None) };
        if list != kind {
            if let Some(l) = list {
                html.push_str(&format!("</{l}>"));
            }
            if let Some(k) = kind {
                flush(&mut para, &mut html);
                html.push_str(&format!("<{k}>"));
            }
            list = kind;
        }
        match item {
            Some(i) => html.push_str(&format!("<li>{}</li>", inline(i))),
            None if line.trim().is_empty() => flush(&mut para, &mut html),
            None => para.push(inline(line.trim())),
        }
    }
    if let Some(l) = list {
        html.push_str(&format!("</{l}>"));
    }
    flush(&mut para, &mut html);
    html
}

/// Drops emphasis markers, keeps list bullets as "•".
pub fn to_plain(md: &str) -> String {
    md.lines()
        .map(|l| {
            let l = match bullet(l) {
                Some(b) => format!("• {b}"),
                None => l.to_string(),
            };
            l.replace("**", "").replace('`', "")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_and_emphasis() {
        let h = super::to_html("Plan:\n- **ship** it\n- test `x`\n\nDone.");
        assert_eq!(h, "<p>Plan:</p><ul><li><strong>ship</strong> it</li><li>test <code>x</code></li></ul><p>Done.</p>");
        assert_eq!(super::to_plain("- **ship** `x`"), "• ship x");
    }
}
