//! EchoConnect, the phone app, as a microphone and a remote — over the link EchoFiles already
//! keeps with it (paired, TLS, Wi-Fi or Bluetooth), so there's no second pairing and no
//! unencrypted audio on the network.
//!
//! EchoFiles connects to EchoScribe's socket, says `bridge`, and from then on the connection
//! carries one JSON object per line both ways:
//!
//! - EchoFiles → EchoScribe: `{"t":"phones","list":[{id,name,online,lan,bluetooth}]}` whenever a
//!   phone comes or goes, and `{"t":"packet","id":…,"body":{…}}` for every `echofiles.scribe`
//!   packet a phone sends.
//! - EchoScribe → EchoFiles: `{"t":"send","id":…,"body":{…}}`, sent on as `echofiles.scribe`.
//!
//! Packet bodies carry an `op`:
//! - phone → laptop: `hello`; `start {session, mode}` (dictate, edit, note); `audio {session,
//!   seq, pcm}` (base64 16 kHz mono s16le, ~200 ms each); `stop {session}`; `cancel`; `pause`;
//!   `undo`; `undo_cleanup`; `paste_last`; `key {key}`; `hinglish`; `code`; `persona`.
//! - laptop → phone: `state {available, phase, text, error, app, persona, paused, hinglish,
//!   code, mic}`; `live {text}`; `capture {session}` (the laptop wants the phone's mic: start
//!   streaming); `release {session}` (stop).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};

use crate::engine::{Cmd, Phase};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phone {
    pub id: String,
    pub name: String,
    pub online: bool,
    pub lan: bool,
    pub bluetooth: bool,
}

struct Session {
    device: String,
    id: u64,
    writer: Option<std::io::PipeWriter>,
    /// The laptop asked for the phone's mic (Right Ctrl with "Phone" picked), rather than the
    /// phone starting a dictation itself.
    laptop_asked: bool,
}

#[derive(Default)]
struct Bridge {
    out: Option<UnixStream>,
    phones: Vec<Phone>,
    session: Option<Session>,
    engine: Option<Sender<Cmd>>,
    state: Value,
    hinglish: bool,
    code: String,
    last_live: Option<Instant>,
}

static B: OnceLock<Mutex<Bridge>> = OnceLock::new();

fn b() -> std::sync::MutexGuard<'static, Bridge> {
    B.get_or_init(|| Mutex::new(Bridge { code: "auto".into(), ..Bridge::default() })).lock().unwrap_or_else(|e| e.into_inner())
}

pub fn init(engine: Sender<Cmd>) {
    b().engine = Some(engine);
}

/// The flags phones show as toggles.
pub fn set_flags(hinglish: bool, code: &str) {
    let mut g = b();
    g.hinglish = hinglish;
    g.code = code.to_string();
}

/// EchoFiles is connected.
pub fn bridged() -> bool {
    b().out.is_some()
}

pub fn phones() -> Vec<Phone> {
    b().phones.clone()
}

/// The phone to use: the first one online.
pub fn online() -> Option<Phone> {
    b().phones.iter().find(|p| p.online).cloned()
}

fn write(g: &mut Bridge, v: &Value) {
    let ok = g.out.as_mut().is_some_and(|s| writeln!(s, "{v}").is_ok());
    if !ok && g.out.is_some() {
        g.out = None;
    }
}

fn send_to(g: &mut Bridge, device: &str, body: Value) {
    let v = json!({ "t": "send", "id": device, "body": body });
    write(g, &v);
}

fn broadcast(g: &mut Bridge, body: Value) {
    let ids: Vec<String> = match &g.session {
        Some(s) => vec![s.device.clone()],
        None => g.phones.iter().filter(|p| p.online).map(|p| p.id.clone()).collect(),
    };
    for id in ids {
        send_to(g, &id, body.clone());
    }
}

fn new_session() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    (t << 8) | (N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) & 0xff)
}

/// Takes over a socket connection that said `bridge`.
pub fn adopt(stream: UnixStream) {
    let Ok(reader) = stream.try_clone() else { return };
    {
        let mut g = b();
        g.out = Some(stream);
        crate::applog::info("EchoFiles connected: phone link available");
    }
    std::thread::Builder::new()
        .name("echoscribe-phone".into())
        .spawn(move || {
            let r = BufReader::new(reader);
            for line in r.lines() {
                let Ok(line) = line else { break };
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    handle(v);
                }
            }
            let mut g = b();
            g.out = None;
            g.phones.iter_mut().for_each(|p| p.online = false);
            if let Some(s) = g.session.take() {
                drop(s.writer);
            }
            crate::applog::info("EchoFiles disconnected");
        })
        .ok();
}

fn handle(v: Value) {
    match v["t"].as_str().unwrap_or("") {
        "phones" => {
            let list: Vec<Phone> = v["list"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| Phone {
                    id: p["id"].as_str().unwrap_or("").into(),
                    name: p["name"].as_str().unwrap_or("Phone").into(),
                    online: p["online"].as_bool().unwrap_or(false),
                    lan: p["lan"].as_bool().unwrap_or(false),
                    bluetooth: p["bluetooth"].as_bool().unwrap_or(false),
                })
                .collect();
            let mut g = b();
            // A phone that went away ends its session.
            if g.session.as_ref().is_some_and(|s| !list.iter().any(|p| p.id == s.device && p.online)) {
                if let Some(s) = g.session.take() {
                    drop(s.writer);
                }
            }
            g.phones = list;
        }
        "packet" => packet(v["id"].as_str().unwrap_or(""), &v["body"]),
        _ => {}
    }
}

fn packet(device: &str, body: &Value) {
    let op = body["op"].as_str().unwrap_or("");
    let engine = b().engine.clone();
    let cmd = |c: Cmd| {
        if let Some(e) = &engine {
            let _ = e.send(c);
        }
    };
    match op {
        "hello" => {
            let mut g = b();
            let st = state_body(&g);
            send_to(&mut g, device, st);
        }
        "start" => {
            let session = body["session"].as_u64().unwrap_or_else(new_session);
            let mode = body["mode"].as_str().unwrap_or("dictate").to_string();
            let Ok((reader, writer)) = std::io::pipe() else { return };
            {
                let mut g = b();
                if g.session.is_some() {
                    send_to(&mut g, device, json!({ "op": "state", "available": true, "phase": "busy", "error": "Already listening" }));
                    return;
                }
                g.session = Some(Session { device: device.to_string(), id: session, writer: Some(writer), laptop_asked: false });
            }
            cmd(Cmd::Remote { reader: Box::new(reader), mode });
        }
        "audio" => {
            let session = body["session"].as_u64().unwrap_or(0);
            let Some(pcm) = body["pcm"].as_str().and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok()) else { return };
            let mut g = b();
            let Some(s) = g.session.as_mut().filter(|s| s.id == session && s.device == device) else { return };
            if s.writer.as_mut().is_some_and(|w| w.write_all(&pcm).is_err()) {
                s.writer = None;
            }
        }
        "stop" => {
            let mut g = b();
            if let Some(s) = g.session.as_mut().filter(|s| s.device == device) {
                // End of stream: the recorder finishes and the dictation is processed.
                s.writer = None;
            }
        }
        "cancel" => {
            {
                let mut g = b();
                if g.session.as_ref().is_some_and(|s| s.device == device) {
                    g.session = None;
                }
            }
            cmd(Cmd::Cancel);
        }
        "pause" => cmd(Cmd::Pause),
        "undo" => cmd(Cmd::Undo),
        "undo_cleanup" => cmd(Cmd::UndoCleanup),
        "paste_last" => cmd(Cmd::PasteLast),
        "hinglish" => cmd(Cmd::Hinglish),
        "code" => cmd(Cmd::Code),
        "persona" => cmd(Cmd::Persona("next".into())),
        "key" => {
            let k = body["key"].as_str().unwrap_or("");
            if ["Return", "Tab", "Escape", "BackSpace"].contains(&k) {
                cmd(Cmd::Key(k.to_string()));
            }
        }
        _ => {}
    }
}

/// Starts a laptop-asked capture from the online phone: returns the PCM stream, or `None`
/// when no phone is reachable.
pub fn capture() -> Option<Box<dyn std::io::Read + Send>> {
    let mut g = b();
    if g.out.is_none() || g.session.is_some() {
        return None;
    }
    let phone = g.phones.iter().find(|p| p.online)?.clone();
    let (reader, writer) = std::io::pipe().ok()?;
    let id = new_session();
    g.session = Some(Session { device: phone.id.clone(), id, writer: Some(writer), laptop_asked: true });
    send_to(&mut g, &phone.id, json!({ "op": "capture", "session": id }));
    Some(Box::new(reader))
}

/// Ends the current session, telling the phone to stop its mic if the laptop asked for it.
/// Dropping the writer ends the stream the recorder reads.
pub fn release() {
    let mut g = b();
    if let Some(s) = g.session.take() {
        if s.laptop_asked {
            send_to(&mut g, &s.device, json!({ "op": "release", "session": s.id }));
        }
        drop(s.writer);
    }
}

fn phase_body(p: &Phase) -> Value {
    match p {
        Phase::Idle => json!({ "phase": "idle" }),
        Phase::Listening { app, persona, paused, mode, .. } => json!({ "phase": if *paused { "paused" } else { "listening" }, "app": app, "persona": persona, "mode": format!("{mode:?}") }),
        Phase::Transcribing { model } => json!({ "phase": "transcribing", "detail": model }),
        Phase::Cleaning { persona, .. } => json!({ "phase": "cleaning", "persona": persona }),
        Phase::Working { title, detail } => json!({ "phase": "working", "detail": format!("{title} {detail}").trim() }),
        Phase::Done { text, app, unsure, .. } => json!({ "phase": "done", "text": text, "app": app, "unsure": unsure }),
        Phase::Error(e) => json!({ "phase": "error", "error": e }),
        Phase::Notice(n) => json!({ "phase": "notice", "detail": n }),
    }
}

fn state_body(g: &Bridge) -> Value {
    let mut st = if g.state.is_object() { g.state.clone() } else { json!({ "phase": "idle" }) };
    st["op"] = json!("state");
    st["available"] = json!(true);
    st["hinglish"] = json!(g.hinglish);
    st["code"] = json!(g.code);
    st
}

/// The engine's phase, mirrored to the phone that's dictating (or every phone when idle).
pub fn on_phase(p: &Phase) {
    let mut g = b();
    g.state = phase_body(p);
    if g.out.is_none() {
        return;
    }
    let st = state_body(&g);
    broadcast(&mut g, st);
}

/// Live words, at most five times a second.
pub fn on_live(text: &str) {
    let mut g = b();
    if g.out.is_none() || g.session.is_none() || g.last_live.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
        return;
    }
    g.last_live = Some(Instant::now());
    let tail: String = text.chars().rev().take(240).collect::<Vec<_>>().into_iter().rev().collect();
    broadcast(&mut g, json!({ "op": "live", "text": tail }));
}
