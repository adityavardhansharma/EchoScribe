//! Cleaning up while you're still talking. With live words on, each time the stream finishes a
//! sentence, everything final so far is cleaned in the background. On release only the words
//! after that point still need cleaning, written as a continuation of what's already done.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::{AppRule, Config, Personality};

pub struct Speculator {
    cfg: Config,
    persona: Personality,
    rule: AppRule,
    context: String,
    code: bool,
    /// (formatted prefix that was cleaned, its cleaned text)
    done: Arc<Mutex<Option<(String, String)>>>,
    busy: Arc<AtomicBool>,
}

impl Speculator {
    pub fn new(cfg: Config, persona: Personality, rule: AppRule, context: String, code: bool) -> Speculator {
        Speculator { cfg, persona, rule, context, code, done: Default::default(), busy: Default::default() }
    }

    /// Hears the finals so far.
    pub fn on_finals(&self, finals: &str) {
        let formatted = crate::format::apply(finals, &self.cfg.format_opts(self.code, false)).text;
        let f = formatted.trim();
        if f.len() < 40 || !f.ends_with(['.', '?', '!']) || self.busy.load(Ordering::Relaxed) {
            return;
        }
        if self.done.lock().unwrap().as_ref().is_some_and(|(p, _)| p == f) {
            return;
        }
        self.busy.store(true, Ordering::Relaxed);
        let (cfg, persona, rule, ctx, done, busy, raw) = (self.cfg.clone(), self.persona.clone(), self.rule.clone(), self.context.clone(), self.done.clone(), self.busy.clone(), f.to_string());
        std::thread::spawn(move || {
            if let Ok(clean) = crate::providers::cleanup(&cfg, &raw, "", &persona, &rule, &ctx, None) {
                *done.lock().unwrap() = Some((raw, clean));
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    /// The cleaned text for `raw`, reusing what's done. `None` means clean it all normally.
    pub fn finish(&self, raw: &str) -> Option<String> {
        // Give an in-flight sentence a moment to land.
        for _ in 0..30 {
            if !self.busy.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let (prefix, cleaned) = self.done.lock().unwrap().clone()?;
        let rest = raw.trim().strip_prefix(prefix.as_str())?.trim();
        // If the speaker backtracked in the second half, clean the whole utterance together so
        // the self-correction can revise the earlier prefix.
        let low = rest.to_lowercase();
        if ["scratch that", "strike that", "cancel that", "actually", "no wait", "i mean", "sorry"].iter().any(|c| low.contains(c)) {
            return None;
        }
        if rest.is_empty() {
            return Some(cleaned);
        }
        let tail = crate::providers::cleanup(&self.cfg, rest, "", &self.persona, &self.rule, &self.context, Some(&cleaned)).ok()?;
        let sep = if cleaned.is_empty() || cleaned.ends_with('\n') || tail.starts_with('\n') { "" } else { " " };
        Some(format!("{cleaned}{sep}{}", tail.trim_start()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speculator_aborts_when_tail_backtracks() {
        let cfg = Config::default();
        let sp = Speculator::new(cfg, Personality::default(), AppRule::default(), String::new(), false);
        *sp.done.lock().unwrap() = Some(("Let's meet at 2 PM.".into(), "Let's meet at 2 PM.".into()));
        // Trailing backtrack cue must discard speculative prefix so full cleanup revises it.
        assert!(sp.finish("Let's meet at 2 PM. Actually make it 3 PM.").is_none());
        // Exact prefix match with no trailing words reuses cached cleanup directly.
        assert_eq!(sp.finish("Let's meet at 2 PM.").as_deref(), Some("Let's meet at 2 PM."));
    }
}
