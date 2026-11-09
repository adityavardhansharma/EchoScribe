//! Live words: audio streams to Deepgram's websocket while you speak, interim results show in
//! the overlay, and the finals become the transcript (no second, batch request).

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, connect};

pub struct Stream {
    audio: Sender<Option<Vec<u8>>>,
    worker: JoinHandle<Option<String>>,
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl Stream {
    /// Opens the socket on a thread. `on_text` hears the finals so far and the text to show
    /// (finals plus the current interim).
    pub fn start(key: String, model: &str, words: &[String], on_text: impl Fn(&str, String) + Send + 'static) -> Stream {
        let mut url = format!(
            "wss://api.deepgram.com/v1/listen?model={}&language=multi&encoding=linear16&sample_rate=16000&channels=1&interim_results=true&smart_format=true&punctuate=true",
            enc(model)
        );
        for w in words.iter().take(60) {
            url.push_str(&format!("&keyterm={}", enc(w)));
        }
        let (tx, rx) = channel();
        let worker = std::thread::Builder::new().name("echoscribe-live".into()).spawn(move || run(url, key, rx, on_text)).expect("live thread");
        Stream { audio: tx, worker }
    }

    pub fn push(&self, pcm: &[i16]) {
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        let _ = self.audio.send(Some(bytes));
    }

    /// Closes the stream and returns the final transcript, or `None` if streaming failed.
    pub fn finish(self) -> Option<String> {
        let _ = self.audio.send(None);
        self.worker.join().ok().flatten().filter(|t| !t.trim().is_empty())
    }
}

fn run(url: String, key: String, rx: Receiver<Option<Vec<u8>>>, on_text: impl Fn(&str, String)) -> Option<String> {
    let pending = crate::netlog::start("deepgram", &url, "live words (streaming)", "audio while you speak".into(), Vec::new());
    let r = stream(url, key, rx, on_text);
    pending.done(&r.clone().ok_or_else(|| "stream failed".to_string()));
    r
}

fn stream(url: String, key: String, rx: Receiver<Option<Vec<u8>>>, on_text: impl Fn(&str, String)) -> Option<String> {
    let mut req = url.into_client_request().ok()?;
    req.headers_mut().insert("Authorization", format!("Token {key}").parse().ok()?);
    let (mut ws, _) = connect(req).ok()?;
    let timeout = Some(Duration::from_millis(15));
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(timeout).ok()?,
        MaybeTlsStream::Rustls(s) => s.get_mut().set_read_timeout(timeout).ok()?,
        _ => {}
    }
    let mut finals: Vec<String> = Vec::new();
    let mut closing: Option<Instant> = None;
    loop {
        if closing.is_none() {
            loop {
                match rx.try_recv() {
                    Ok(Some(b)) => {
                        ws.send(Message::Binary(b)).ok()?;
                    }
                    Ok(None) | Err(TryRecvError::Disconnected) => {
                        let _ = ws.send(Message::Text(r#"{"type":"CloseStream"}"#.into()));
                        closing = Some(Instant::now());
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        if closing.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            break;
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if v["type"] == "Metadata" {
                    break;
                }
                let alt = v["channel"]["alternatives"][0]["transcript"].as_str().unwrap_or("").trim().to_string();
                if v["is_final"].as_bool() == Some(true) {
                    if !alt.is_empty() {
                        finals.push(alt);
                    }
                    let f = finals.join(" ");
                    on_text(&f, f.clone());
                } else if !alt.is_empty() {
                    let f = finals.join(" ");
                    on_text(&f, format!("{f} {alt}").trim().to_string());
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
    Some(finals.join(" "))
}
