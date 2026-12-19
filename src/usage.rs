//! What the cloud calls cost this month: audio minutes per transcriber and tokens per chat
//! model, priced from a small rate table. Drives the Home figure, the budget warning at 80%
//! and the optional hard stop.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Month {
    pub month: String,
    /// provider → seconds of audio.
    pub audio: BTreeMap<String, f64>,
    /// provider → tokens.
    pub tokens: BTreeMap<String, u64>,
    pub calls: u64,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path() -> std::path::PathBuf {
    data_dir().join("usage.json")
}

fn this_month() -> String {
    let days = crate::history::now() / 86_400;
    // Month key from the civil date.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y}-{m:02}")
}

pub fn load() -> Month {
    let m: Month = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if m.month == this_month() { m } else { Month { month: this_month(), ..Month::default() } }
}

fn save(m: &Month) {
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string(m) {
        let _ = std::fs::write(path(), s);
    }
}

pub fn add_audio(provider: &str, seconds: f64) {
    if provider == "local" {
        return;
    }
    let _g = LOCK.lock().unwrap();
    let mut m = load();
    *m.audio.entry(provider.to_string()).or_insert(0.0) += seconds;
    m.calls += 1;
    save(&m);
}

pub fn add_tokens(provider: &str, tokens: u64) {
    let _g = LOCK.lock().unwrap();
    let mut m = load();
    *m.tokens.entry(provider.to_string()).or_insert(0) += tokens;
    m.calls += 1;
    save(&m);
}

/// USD per minute of audio.
fn audio_rate(provider: &str) -> f64 {
    match provider {
        "deepgram" => 0.0043,
        "sarvam" => 0.006,
        // $0.16/hour from January 2027 (a launch price of $0.06 runs until then).
        "fish" => 0.0027,
        "groq" => 0.0007,
        "openrouter" => 0.003,
        _ => 0.0,
    }
}

/// USD per million tokens (blended in/out).
fn token_rate(provider: &str) -> f64 {
    match provider {
        "sarvam" => 0.5,
        "groq" => 0.7,
        "openrouter" => 1.5,
        _ => 0.0,
    }
}

impl Month {
    pub fn cost(&self) -> f64 {
        self.audio.iter().map(|(p, s)| s / 60.0 * audio_rate(p)).sum::<f64>() + self.tokens.iter().map(|(p, t)| *t as f64 / 1e6 * token_rate(p)).sum::<f64>()
    }

    pub fn breakdown(&self) -> Vec<(String, f64)> {
        let mut by: BTreeMap<String, f64> = BTreeMap::new();
        for (p, s) in &self.audio {
            *by.entry(p.clone()).or_insert(0.0) += s / 60.0 * audio_rate(p);
        }
        for (p, t) in &self.tokens {
            *by.entry(p.clone()).or_insert(0.0) += *t as f64 / 1e6 * token_rate(p);
        }
        let mut v: Vec<(String, f64)> = by.into_iter().collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v
    }
}

/// `Err` when the budget is used up and blocking is on.
pub fn guard(budget: f32, block: bool) -> Result<(), String> {
    if budget <= 0.0 || !block {
        return Ok(());
    }
    let c = load().cost();
    if c >= budget as f64 { Err(format!("Monthly budget of ${budget:.2} reached (${c:.2} used). Raise it in Settings.")) } else { Ok(()) }
}

/// Fraction of the budget used, if one is set.
pub fn used_fraction(budget: f32) -> Option<f64> {
    (budget > 0.0).then(|| load().cost() / budget as f64)
}
