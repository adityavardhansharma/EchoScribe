//! Live words: audio streams over a WebSocket while you speak (Deepgram or Sarvam), interim
//! results show in the overlay, and the flushed result becomes the transcript (eliminating the
//! post-release batch upload wait). Falls back seamlessly to batch REST if streaming fails.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, connect};

#[derive(Clone, Debug, Default)]
pub struct Streamed {
    pub text: String,
    pub languages: String,
}

pub struct Stream {
    audio: Sender<Option<Vec<i16>>>,
    worker: JoinHandle<Option<Streamed>>,
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn supports(model: &str) -> bool {
    matches!(crate::providers::provider_of(model), "deepgram" | "sarvam")
}

impl Stream {
    /// Opens a Deepgram streaming socket on a background thread.
    pub fn start_deepgram(key: String, model: &str, words: &[String], on_text: impl Fn(&str, String) + Send + 'static) -> Stream {
        let mut url = format!(
            "wss://api.deepgram.com/v1/listen?model={}&language=multi&encoding=linear16&sample_rate=16000&channels=1&interim_results=true&smart_format=true&punctuate=true",
            enc(model)
        );
        for w in words.iter().take(60) {
            url.push_str(&format!("&keyterm={}", enc(w)));
        }
        let (tx, rx) = channel();
        let worker = std::thread::Builder::new().name("echoscribe-live-dg".into()).spawn(move || run_deepgram(url, key, rx, on_text)).expect("live thread");
        Stream { audio: tx, worker }
    }

    /// Opens a Sarvam streaming socket (`saaras:v4`) on a background thread.
    pub fn start_sarvam(key: String, model: &str, codemix: bool, on_text: impl Fn(&str, String) + Send + 'static) -> Stream {
        let mode = if codemix { "codemix" } else { "transcribe" };
        let url = format!(
            "wss://api.sarvam.ai/speech-to-text/ws?model={}&language-code=unknown&mode={mode}&sample_rate=16000&flush_signal=true",
            enc(model)
        );
        let (tx, rx) = channel();
        let worker = std::thread::Builder::new().name("echoscribe-live-sv".into()).spawn(move || run_sarvam(url, key, rx, on_text)).expect("live thread");
        Stream { audio: tx, worker }
    }

    pub fn push(&self, pcm: &[i16]) {
        if !pcm.is_empty() {
            let _ = self.audio.send(Some(pcm.to_vec()));
        }
    }

    /// Closes the stream and returns the final transcript, or `None` if streaming failed.
    pub fn finish(self) -> Option<Streamed> {
        let _ = self.audio.send(None);
        self.worker.join().ok().flatten().filter(|r| !r.text.trim().is_empty())
    }
}

fn set_read_timeout(ws: &mut tungstenite::WebSocket<MaybeTlsStream<std::net::TcpStream>>, timeout: Duration) -> Option<()> {
    let t = Some(timeout);
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(t).ok()?,
        MaybeTlsStream::Rustls(s) => s.get_mut().set_read_timeout(t).ok()?,
        _ => {}
    }
    Some(())
}

fn run_deepgram(url: String, key: String, rx: Receiver<Option<Vec<i16>>>, on_text: impl Fn(&str, String)) -> Option<Streamed> {
    let pending = crate::netlog::start("deepgram", &url, "live words (streaming)", "audio while you speak".into(), Vec::new());
    let (r, samples) = stream_deepgram(url, key, rx, on_text);
    if r.is_some() && samples > 0 {
        crate::usage::add_audio("deepgram", samples as f64 / crate::audio::RATE as f64);
    }
    pending.done(&r.as_ref().map(|s| s.text.clone()).ok_or_else(|| "stream failed".to_string()));
    r
}

fn stream_deepgram(url: String, key: String, rx: Receiver<Option<Vec<i16>>>, on_text: impl Fn(&str, String)) -> (Option<Streamed>, usize) {
    let Ok(mut req) = url.into_client_request() else { return (None, 0) };
    let Ok(auth) = format!("Token {key}").parse() else { return (None, 0) };
    req.headers_mut().insert("Authorization", auth);
    let Ok((mut ws, _)) = connect(req) else { return (None, 0) };
    if set_read_timeout(&mut ws, Duration::from_millis(15)).is_none() {
        return (None, 0);
    }
    let mut finals: Vec<String> = Vec::new();
    let mut last_interim = String::new();
    let mut langs: Vec<String> = Vec::new();
    let mut closing: Option<Instant> = None;
    let mut samples = 0usize;
    loop {
        if closing.is_none() {
            loop {
                match rx.try_recv() {
                    Ok(Some(pcm)) => {
                        samples += pcm.len();
                        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
                        if ws.send(Message::Binary(bytes)).is_err() {
                            return (None, samples);
                        }
                    }
                    Ok(None) | Err(TryRecvError::Disconnected) => {
                        // Finalize flushes pending audio into final tokens immediately before CloseStream.
                        let _ = ws.send(Message::Text(r#"{"type":"Finalize"}"#.into()));
                        let _ = ws.send(Message::Text(r#"{"type":"CloseStream"}"#.into()));
                        closing = Some(Instant::now());
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        if closing.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
            break;
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if v["type"] == "Metadata" {
                    break;
                }
                let alt_obj = &v["channel"]["alternatives"][0];
                let alt = alt_obj["transcript"].as_str().unwrap_or("").trim().to_string();
                if let Some(arr) = alt_obj["languages"].as_array() {
                    for l in arr.iter().filter_map(|x| x.as_str()) {
                        if !langs.iter().any(|existing| existing == l) {
                            langs.push(l.to_string());
                        }
                    }
                }
                if v["is_final"].as_bool() == Some(true) {
                    if !alt.is_empty() {
                        finals.push(alt);
                    }
                    last_interim.clear();
                    let f = finals.join(" ");
                    on_text(&f, f.clone());
                } else if !alt.is_empty() {
                    last_interim = alt.clone();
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
    // Never lose trailing words that were still interim when the socket closed or timed out.
    if !last_interim.is_empty() {
        finals.push(last_interim);
    }
    (Some(Streamed { text: finals.join(" "), languages: langs.join(", ") }), samples)
}

fn run_sarvam(url: String, key: String, rx: Receiver<Option<Vec<i16>>>, on_text: impl Fn(&str, String)) -> Option<Streamed> {
    let pending = crate::netlog::start("sarvam", &url, "live words (streaming)", "audio while you speak".into(), Vec::new());
    let (r, samples) = stream_sarvam(url, key, rx, on_text);
    if r.is_some() && samples > 0 {
        crate::usage::add_audio("sarvam", samples as f64 / crate::audio::RATE as f64);
    }
    pending.done(&r.as_ref().map(|s| s.text.clone()).ok_or_else(|| "stream failed".to_string()));
    r
}

/// Sends ~240 ms WAV chunks over Sarvam's WebSocket so transcription runs in parallel with speech,
/// then sends `{"type":"flush"}` on release so the final segment returns immediately.
fn stream_sarvam(url: String, key: String, rx: Receiver<Option<Vec<i16>>>, on_text: impl Fn(&str, String)) -> (Option<Streamed>, usize) {
    let Ok(mut req) = url.into_client_request() else { return (None, 0) };
    let Ok(auth) = key.parse() else { return (None, 0) };
    req.headers_mut().insert("Api-Subscription-Key", auth);
    let Ok((mut ws, _)) = connect(req) else { return (None, 0) };
    if set_read_timeout(&mut ws, Duration::from_millis(20)).is_none() {
        return (None, 0);
    }
    const CHUNK_SAMPLES: usize = (crate::audio::RATE as usize * 240) / 1000;
    let mut buf: Vec<i16> = Vec::with_capacity(CHUNK_SAMPLES * 2);
    let mut parts: Vec<String> = Vec::new();
    let mut langs: Vec<String> = Vec::new();
    let mut closing: Option<Instant> = None;
    let mut got_post_flush = false;
    let mut samples = 0usize;

    let send_chunk = |ws: &mut tungstenite::WebSocket<MaybeTlsStream<std::net::TcpStream>>, pcm: &[i16]| -> bool {
        let wav = crate::audio::wav(pcm);
        let b64 = base64::engine::general_purpose::STANDARD.encode(wav);
        let msg = json!({
            "audio": {
                "data": b64,
                "sample_rate": crate::audio::RATE,
                "encoding": "audio/wav"
            }
        });
        ws.send(Message::Text(msg.to_string().into())).is_ok()
    };

    loop {
        if closing.is_none() {
            loop {
                match rx.try_recv() {
                    Ok(Some(pcm)) => {
                        samples += pcm.len();
                        buf.extend_from_slice(&pcm);
                        while buf.len() >= CHUNK_SAMPLES {
                            let piece: Vec<i16> = buf.drain(..CHUNK_SAMPLES).collect();
                            if !send_chunk(&mut ws, &piece) {
                                return (None, samples);
                            }
                        }
                    }
                    Ok(None) | Err(TryRecvError::Disconnected) => {
                        if !buf.is_empty() && !send_chunk(&mut ws, &buf) {
                            return (None, samples);
                        }
                        buf.clear();
                        let _ = ws.send(Message::Text(r#"{"type":"flush"}"#.into()));
                        closing = Some(Instant::now());
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        if got_post_flush || closing.is_some_and(|t| t.elapsed() > Duration::from_millis(3200)) {
            break;
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                match v["type"].as_str().unwrap_or("") {
                    "data" => {
                        let data = &v["data"];
                        if let Some(l) = data["language_code"].as_str().filter(|l| !l.is_empty())
                            && !langs.iter().any(|existing| existing == l)
                        {
                            langs.push(l.to_string());
                        }
                        let piece = data["transcript"].as_str().unwrap_or("").trim();
                        if !piece.is_empty() {
                            let joined = parts.join(" ");
                            if !joined.is_empty() && piece.starts_with(&joined) {
                                parts.clear();
                                parts.push(piece.to_string());
                            } else if parts.last().map(String::as_str) != Some(piece) {
                                parts.push(piece.to_string());
                            }
                            let f = parts.join(" ");
                            on_text(&f, f.clone());
                        }
                        if closing.is_some() {
                            got_post_flush = true;
                        }
                    }
                    "error" => {
                        if parts.is_empty() {
                            return (None, samples);
                        }
                        break;
                    }
                    _ => {}
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
    let _ = ws.close(None);
    let text = parts.join(" ");
    if text.trim().is_empty() {
        (None, samples)
    } else {
        (Some(Streamed { text, languages: langs.join(", ") }), samples)
    }
}
