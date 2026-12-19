//! API keys in the system keyring, through libsecret's `secret-tool` (Secret Service: GNOME
//! Keyring, KWallet). Keys are cached in memory after the first lookup.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

pub const PROVIDERS: [&str; 5] = ["deepgram", "sarvam", "fish", "openrouter", "groq"];

fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn get(provider: &str) -> Option<String> {
    if let Some(v) = cache().lock().unwrap().get(provider) {
        return v.clone();
    }
    let out = Command::new("secret-tool")
        .args(["lookup", "service", "echoscribe", "provider", provider])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let v = (out.status.success() && !v.is_empty()).then_some(v);
    cache().lock().unwrap().insert(provider.to_string(), v.clone());
    v
}

pub fn has(provider: &str) -> bool {
    get(provider).is_some()
}

pub fn set(provider: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("The key is empty".into());
    }
    let mut child = Command::new("secret-tool")
        .args(["store", "--label", &format!("EchoScribe {provider} API key"), "service", "echoscribe", "provider", provider])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("secret-tool is not available: {e}"))?;
    child.stdin.take().unwrap().write_all(key.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("Keyring refused the key: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    cache().lock().unwrap().insert(provider.to_string(), Some(key.to_string()));
    Ok(())
}

pub fn clear(provider: &str) {
    let _ = Command::new("secret-tool").args(["clear", "service", "echoscribe", "provider", provider]).status();
    cache().lock().unwrap().insert(provider.to_string(), None);
}

/// Drops cached lookups so another process's changes are seen.
pub fn forget() {
    cache().lock().unwrap().clear();
}

/// `sk_live_abcd…a91f` → `••••••••a91f`.
pub fn mask(key: &str) -> String {
    let tail: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{} {tail}", "•".repeat(12))
}
