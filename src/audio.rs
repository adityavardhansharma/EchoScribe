//! Microphone capture. Audio is 16 kHz mono s16 PCM from one of three sources:
//! - `pw-record` (or `ffmpeg` from PulseAudio) started for each recording;
//! - a pre-roll capture that stays running with a 600 ms ring buffer, so the first word isn't
//!   clipped while a fresh capture spins up (opt-in, and shown in the bar);
//! - a phone through EchoConnect (see `phone`), any `Read` of the same PCM.
//!
//! Every source feeds a `Sink` that keeps the samples, reports a 0..1 level every 30 ms, tees the
//! PCM to live streaming, and stops at the length cap on its own. A recording can be paused
//! (chunks are dropped, not kept), warns once if the microphone gives nothing at all, and a
//! capture that dies mid-recording (a USB mic pulled out) restarts on the default input.

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Wakes a post-release tail wait early when the user immediately starts a new dictation.
#[derive(Default)]
pub struct TailGate {
    cancelled: Mutex<bool>,
    cv: Condvar,
}

impl TailGate {
    pub fn new() -> Arc<TailGate> {
        Arc::new(TailGate::default())
    }

    pub fn cancel(&self) {
        *self.cancelled.lock().unwrap() = true;
        self.cv.notify_all();
    }

    fn wait_slice(&self, dur: Duration) -> bool {
        let g = self.cancelled.lock().unwrap();
        if *g {
            return true;
        }
        let (g, _) = self.cv.wait_timeout(g, dur).unwrap();
        *g
    }
}

pub const RATE: u32 = 16_000;
const PREROLL_SAMPLES: usize = (RATE as usize) * 6 / 10;

type PcmHook = Box<dyn Fn(&[i16]) + Send>;

/// The chosen input: a PipeWire node name, or empty for the default.
static MIC: RwLock<String> = RwLock::new(String::new());
static PAUSED: AtomicBool = AtomicBool::new(false);
/// Called once per recording when nothing at all arrives in the first 1.2 s.
static SILENT_HOOK: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

pub fn set_mic(name: &str) {
    let name = if name == "phone" { "" } else { name };
    let changed = *MIC.read().unwrap() != name;
    *MIC.write().unwrap() = name.to_string();
    // A running pre-roll capture follows the new choice.
    if changed && preroll_running() {
        set_preroll(false);
        set_preroll(true);
    }
}

pub fn set_paused(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}

pub fn on_silent_mic(f: impl Fn() + Send + 'static) {
    *SILENT_HOOK.lock().unwrap() = Some(Box::new(f));
}

/// An input the mic picker offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Mic {
    pub name: String,
    pub label: String,
    pub default: bool,
}

/// A device as a person would name it: PipeWire's "Ryzen HD Audio Controller Analog Stereo"
/// is "Ryzen HD Audio" to anyone choosing a mic.
fn tidy(desc: &str) -> String {
    let mut d = desc.trim().to_string();
    for tail in [" Analog Stereo", " Digital Stereo", " Analog Mono", " Mono", " Stereo", " Controller"] {
        if let Some(rest) = d.strip_suffix(tail) {
            d = rest.to_string();
        }
    }
    if d.is_empty() { desc.to_string() } else { d }
}

/// Microphones PipeWire knows (monitors of outputs left out).
pub fn mics() -> Vec<Mic> {
    let default = Command::new("pactl").arg("get-default-source").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let json = Command::new("pactl").args(["--format=json", "list", "sources"]).output().ok().filter(|o| o.status.success());
    if let Some(out) = json && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
        return v
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| !s["name"].as_str().unwrap_or("").ends_with(".monitor"))
            .map(|s| {
                let name = s["name"].as_str().unwrap_or("").to_string();
                Mic { label: tidy(s["description"].as_str().unwrap_or(&name)), default: name == default, name }
            })
            .collect();
    }
    // Older pactl: names only.
    let short = Command::new("pactl").args(["list", "short", "sources"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    short
        .lines()
        .filter_map(|l| l.split('\t').nth(1))
        .filter(|n| !n.ends_with(".monitor"))
        .map(|n| Mic { name: n.to_string(), label: n.to_string(), default: n == default })
        .collect()
}

/// One recording's consumer of PCM.
struct Sink {
    samples: Vec<i16>,
    max: usize,
    smooth: f32,
    on_level: Box<dyn Fn(f32) + Send>,
    on_cap: Option<Box<dyn FnOnce() + Send>>,
    on_pcm: Option<PcmHook>,
    fed: usize,
    peak: u32,
    warned: bool,
    /// From a phone: silence there isn't a broken mic here.
    remote: bool,
}

impl Sink {
    /// Takes a chunk; true once the cap is reached.
    fn feed(&mut self, pcm: &[i16]) -> bool {
        if PAUSED.load(Ordering::Relaxed) {
            (self.on_level)(0.0);
            return false;
        }
        self.fed += pcm.len();
        self.peak = self.peak.max(pcm.iter().map(|s| (*s as i32).unsigned_abs()).max().unwrap_or(0));
        if !self.warned && self.fed > RATE as usize * 6 / 5 {
            self.warned = true;
            // A live mic always has some noise; true zeros (or nearly) mean muted or wrong input.
            if self.peak < 24 && !self.remote && let Some(f) = SILENT_HOOK.lock().unwrap().as_ref() {
                f();
            }
        }
        let rms = (pcm.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
        let db = 20.0 * rms.max(1e-6).log10();
        let meter = ((db + 55.0) / 50.0).clamp(0.0, 1.0);
        self.smooth = if meter > self.smooth { meter } else { self.smooth * 0.82 + meter * 0.18 };
        if let Some(f) = &self.on_pcm {
            f(pcm);
        }
        self.samples.extend_from_slice(pcm);
        (self.on_level)(self.smooth);
        if self.samples.len() >= self.max {
            if let Some(f) = self.on_cap.take() {
                f();
            }
            return true;
        }
        false
    }
}

/// Reads s16le bytes into PCM chunks of about 30 ms and hands them to `each`; stops when the
/// reader ends or `each` returns false.
fn pump(mut src: impl Read, mut each: impl FnMut(&[i16]) -> bool) {
    let mut chunk = [0u8; 960];
    let mut carry: Option<u8> = None;
    loop {
        let n = match src.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut bytes: Vec<u8> = carry.take().into_iter().collect();
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() % 2 == 1 {
            carry = bytes.pop();
        }
        let pcm: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        if !each(&pcm) {
            break;
        }
    }
}

fn spawn_capture() -> std::io::Result<Child> {
    let mic = MIC.read().unwrap().clone();
    spawn_capture_from(&mic)
}

fn spawn_capture_from(mic: &str) -> std::io::Result<Child> {
    // `--raw`: piped to stdout without it, pw-record 1.6 writes a `.snd` container (a header,
    // then big-endian samples), which read as little-endian PCM is full-scale noise.
    // `--latency 20ms`: overrides pw-record's 100 ms default so samples flush promptly on release.
    let mut args: Vec<&str> = vec!["--raw", "--latency", "20ms", "--rate", "16000", "--channels", "1", "--format", "s16"];
    if !mic.is_empty() {
        args.extend(["--target", mic]);
    }
    args.push("-");
    let pw = Command::new("pw-record")
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn();
    match pw {
        Ok(c) => Ok(c),
        Err(_) => Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-f", "pulse", "-i", if mic.is_empty() { "default" } else { mic }, "-ac", "1", "-ar", "16000", "-f", "s16le", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn(),
    }
}

// ---------------------------------------------------------------- pre-roll

struct Preroll {
    ring: Mutex<VecDeque<i16>>,
    active: Mutex<Option<Sink>>,
    child: Mutex<Option<Child>>,
}

static PREROLL: OnceLock<Arc<Preroll>> = OnceLock::new();

/// Keeps a capture running with a short ring buffer. Turning it off kills the capture.
pub fn set_preroll(on: bool) {
    if on {
        if PREROLL.get().is_some_and(|p| p.child.lock().unwrap().is_some()) {
            return;
        }
        let Ok(mut child) = spawn_capture() else { return };
        let Some(out) = child.stdout.take() else { return };
        let pid = child.id();
        let p = PREROLL.get_or_init(|| Arc::new(Preroll { ring: Mutex::new(VecDeque::new()), active: Mutex::new(None), child: Mutex::new(None) })).clone();
        *p.child.lock().unwrap() = Some(child);
        std::thread::Builder::new()
            .name("echoscribe-preroll".into())
            .spawn(move || {
                pump(out, |pcm| {
                    {
                        let mut r = p.ring.lock().unwrap();
                        r.extend(pcm.iter().copied());
                        let over = r.len().saturating_sub(PREROLL_SAMPLES);
                        r.drain(..over);
                    }
                    // At the cap the recorder's stop collects the samples, so the answer isn't needed.
                    if let Some(s) = p.active.lock().unwrap().as_mut() {
                        s.feed(pcm);
                    }
                    true
                });
                // Clear dead child handle if this capture exited unexpectedly (e.g. USB mic unplugged)
                // so `preroll_running()` accurately reports false and future recordings fall back cleanly.
                let mut guard = p.child.lock().unwrap();
                if guard.as_ref().is_some_and(|c| c.id() == pid) {
                    if let Some(mut c) = guard.take() {
                        let _ = c.wait();
                    }
                }
            })
            .ok();
    } else if let Some(p) = PREROLL.get() {
        if let Some(mut c) = p.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        p.ring.lock().unwrap().clear();
    }
}

pub fn preroll_running() -> bool {
    PREROLL.get().is_some_and(|p| p.child.lock().unwrap().is_some())
}

// ---------------------------------------------------------------- recorder

enum Source {
    Own {
        child: Arc<Mutex<Option<Child>>>,
        reader: Option<JoinHandle<Vec<i16>>>,
        /// Graceful shutdown: don't restart capture or fire `on_cap`, but keep draining the pipe to EOF.
        finishing: Arc<AtomicBool>,
        /// Hard cancel: exit `pump()` immediately without draining.
        abort: Arc<AtomicBool>,
        /// Set once the reader has finished (e.g. phone hung up or cap hit).
        ended: Arc<AtomicBool>,
    },
    Preroll,
}

pub struct Recorder {
    source: Source,
}

impl Recorder {
    /// `on_level` hears the meter (0..1) about 33 times a second; `on_cap` runs once if the
    /// recording reaches `max_seconds` by itself; `on_pcm` sees every chunk (live streaming).
    pub fn start(
        max_seconds: u32,
        on_level: impl Fn(f32) + Send + 'static,
        on_cap: impl FnOnce() + Send + 'static,
        on_pcm: Option<PcmHook>,
    ) -> std::io::Result<Recorder> {
        PAUSED.store(false, Ordering::Relaxed);
        let mut sink = Sink {
            samples: Vec::with_capacity(RATE as usize * 10),
            max: (max_seconds.max(1) * RATE) as usize,
            smooth: 0.0,
            on_level: Box::new(on_level),
            on_cap: Some(Box::new(on_cap)),
            on_pcm,
            fed: 0,
            peak: 0,
            warned: false,
            remote: false,
        };
        if let Some(p) = PREROLL.get().filter(|_| preroll_running()) {
            // If a previous recording's release tail is draining right now, give it a moment
            // to collect its samples before attaching the new sink.
            let wait_until = Instant::now() + Duration::from_millis(80);
            while p.active.lock().unwrap().is_some() && Instant::now() < wait_until {
                std::thread::sleep(Duration::from_millis(5));
            }
            let lead: Vec<i16> = p.ring.lock().unwrap().iter().copied().collect();
            if let Some(f) = &sink.on_pcm {
                f(&lead);
            }
            sink.samples.extend_from_slice(&lead);
            *p.active.lock().unwrap() = Some(sink);
            return Ok(Recorder { source: Source::Preroll });
        }
        let mut child = spawn_capture()?;
        let out = child.stdout.take().expect("piped stdout");
        Ok(Self::with_reader(out, sink, Some(child)))
    }

    /// Records from any reader of 16 kHz mono s16le PCM (a phone over the network).
    pub fn from_reader(
        src: impl Read + Send + 'static,
        max_seconds: u32,
        on_level: impl Fn(f32) + Send + 'static,
        on_cap: impl FnOnce() + Send + 'static,
        on_pcm: Option<PcmHook>,
    ) -> Recorder {
        PAUSED.store(false, Ordering::Relaxed);
        let sink = Sink { samples: Vec::new(), max: (max_seconds.max(1) * RATE) as usize, smooth: 0.0, on_level: Box::new(on_level), on_cap: Some(Box::new(on_cap)), on_pcm, fed: 0, peak: 0, warned: false, remote: true };
        Self::with_reader(src, sink, None)
    }

    fn with_reader(src: impl Read + Send + 'static, mut sink: Sink, child: Option<Child>) -> Recorder {
        let finishing = Arc::new(AtomicBool::new(false));
        let abort = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let (fin, ab, en) = (finishing.clone(), abort.clone(), ended.clone());
        let own_capture = child.is_some();
        let child = Arc::new(Mutex::new(child));
        let ch = child.clone();
        let reader = std::thread::spawn(move || {
            let mut capped = false;
            pump(src, |pcm| {
                if ab.load(Ordering::Relaxed) {
                    return false;
                }
                let hit_cap = sink.feed(pcm);
                if hit_cap {
                    capped = true;
                    return false;
                }
                true
            });
            // Our capture died mid-recording (a USB mic unplugged): carry on with the default
            // input, up to twice. Never restart once graceful shutdown or cancel began.
            let mut restarts = 0;
            while own_capture && !capped && !fin.load(Ordering::Relaxed) && !ab.load(Ordering::Relaxed) && restarts < 2 {
                restarts += 1;
                crate::applog::warn("microphone capture ended mid-recording; switching to the default input");
                let Ok(mut c) = spawn_capture_from("") else { break };
                let Some(out) = c.stdout.take() else { break };
                *ch.lock().unwrap() = Some(c);
                pump(out, |pcm| {
                    if ab.load(Ordering::Relaxed) {
                        return false;
                    }
                    let hit_cap = sink.feed(pcm);
                    if hit_cap {
                        capped = true;
                        return false;
                    }
                    true
                });
            }
            en.store(true, Ordering::Relaxed);
            // The source ended on its own (a phone hung up): treat it as the stop.
            if !fin.load(Ordering::Relaxed) && !ab.load(Ordering::Relaxed) && let Some(f) = sink.on_cap.take() {
                f();
            }
            sink.samples
        });
        Recorder { source: Source::Own { child, reader: Some(reader), finishing, abort, ended } }
    }

    /// Stops cleanly with no extra tail wait, draining buffered audio.
    pub fn stop(self) -> Vec<i16> {
        self.stop_with_tail(0, None, || {})
    }

    /// Waits up to `tail_ms` so the final syllable after lifting a push-to-talk key is captured,
    /// runs `before_drain` (e.g. releasing a phone mic), then shuts capture down gracefully so
    /// every sample buffered in PipeWire and the pipe is drained rather than discarded.
    /// Returns early from the tail wait if `gate` is cancelled or the stream already ended.
    pub fn stop_with_tail(mut self, tail_ms: u32, gate: Option<&TailGate>, before_drain: impl FnOnce()) -> Vec<i16> {
        if tail_ms > 0 {
            let deadline = Instant::now() + Duration::from_millis(tail_ms as u64);
            while Instant::now() < deadline {
                if let Source::Own { ended, .. } = &self.source && ended.load(Ordering::Relaxed) {
                    break;
                }
                let rem = deadline.saturating_duration_since(Instant::now());
                let slice = rem.min(Duration::from_millis(25));
                if let Some(g) = gate {
                    if g.wait_slice(slice) {
                        break;
                    }
                } else {
                    std::thread::sleep(slice);
                }
            }
        }
        before_drain();
        self.drain()
    }

    /// Stops immediately and discards buffered audio (cancel, short tap, password field).
    pub fn cancel(mut self) {
        self.abort_now();
    }

    /// Graceful stop: signals the capture child with SIGTERM, waits briefly for it to flush
    /// stdout and exit (falling back to SIGKILL only if it refuses), and joins the reader after
    /// it drains the pipe to EOF.
    fn drain(&mut self) -> Vec<i16> {
        match &mut self.source {
            Source::Preroll => PREROLL.get().and_then(|p| p.active.lock().unwrap().take()).map(|s| s.samples).unwrap_or_default(),
            Source::Own { child, reader, finishing, .. } => {
                finishing.store(true, Ordering::Relaxed);
                if let Some(c) = child.lock().unwrap().as_mut() {
                    let _ = Command::new("kill").args(["-TERM", &c.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                    let wait_until = Instant::now() + Duration::from_millis(300);
                    let mut exited = false;
                    while Instant::now() < wait_until {
                        if matches!(c.try_wait(), Ok(Some(_))) {
                            exited = true;
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    if !exited {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                reader.take().and_then(|r| r.join().ok()).unwrap_or_default()
            }
        }
    }

    fn abort_now(&mut self) {
        match &mut self.source {
            Source::Preroll => {
                if let Some(p) = PREROLL.get() {
                    let _ = p.active.lock().unwrap().take();
                }
            }
            Source::Own { child, reader, finishing, abort, .. } => {
                finishing.store(true, Ordering::Relaxed);
                abort.store(true, Ordering::Relaxed);
                if let Some(c) = child.lock().unwrap().as_mut() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                let _ = reader.take().and_then(|r| r.join().ok());
            }
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let live = match &self.source {
            Source::Own { reader, .. } => reader.is_some(),
            Source::Preroll => PREROLL.get().is_some_and(|p| p.active.lock().unwrap().is_some()),
        };
        if live {
            self.abort_now();
        }
    }
}

/// 20 ms frame energies (RMS).
fn frames(pcm: &[i16]) -> Vec<f32> {
    pcm.chunks(RATE as usize / 50).map(|f| (f.iter().map(|&s| (s as f32).powi(2)).sum::<f32>() / f.len().max(1) as f32).sqrt()).collect()
}

/// Estimates ambient noise floor from the 5th-percentile frame energy, capped so continuous
/// speech (where even the quietest frames contain voice) can never inflate the floor above speech.
fn threshold(e: &[f32]) -> f32 {
    let mut sorted = e.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let floor = sorted.get(sorted.len() / 20).copied().unwrap_or(0.0).min(350.0);
    (floor * 2.2).max(150.0)
}

/// Any 20 ms frame above this RMS (~-34 dBFS) is unambiguously louder than room tone.
const ABS_SPEECH_RMS: f32 = 650.0;

fn is_speech_frame(rms: f32, th: f32) -> bool {
    rms > th || rms > ABS_SPEECH_RMS
}

/// Whether a clip holds any speech at all (at least 80 ms above threshold, or 60 ms clearly loud).
/// Silence sent to a transcriber comes back as invented text ("Thank you.").
pub fn has_speech(pcm: &[i16]) -> bool {
    let e = frames(pcm);
    if e.is_empty() {
        return false;
    }
    let th = threshold(&e);
    let active = e.iter().filter(|x| is_speech_frame(**x, th)).count();
    let loud = e.iter().filter(|x| **x > ABS_SPEECH_RMS).count();
    active >= 4 || loud >= 3
}

/// Cuts leading and trailing silence, keeping 300 ms before the onset and 380 ms after the
/// last speech frame so soft trailing consonants ("s", "t", "f") are never clipped.
pub fn trim_silence(pcm: &[i16]) -> Vec<i16> {
    let e = frames(pcm);
    let th = threshold(&e);
    let (Some(first), Some(last)) = (e.iter().position(|x| is_speech_frame(*x, th)), e.iter().rposition(|x| is_speech_frame(*x, th))) else {
        return pcm.to_vec();
    };
    let frame = RATE as usize / 50;
    let lead_pad = (RATE as usize * 30) / 100;
    let trail_pad = (RATE as usize * 38) / 100;
    let start = (first * frame).saturating_sub(lead_pad);
    let end = ((last + 1) * frame + trail_pad).min(pcm.len());
    pcm[start..end].to_vec()
}

pub fn seconds(pcm: &[i16]) -> f32 {
    pcm.len() as f32 / RATE as f32
}

/// Scales quiet audio using the 99th-percentile sample (so a single key-click doesn't defeat gain)
/// with a soft limiter above 28,000 to avoid harsh digital clipping.
fn apply_gain(pcm: &mut [i16], target: f32, max_gain: f32) {
    if pcm.is_empty() {
        return;
    }
    let mut abs: Vec<u16> = pcm.iter().step_by(4).map(|&s| (s as i32).unsigned_abs().min(32768) as u16).collect();
    if abs.is_empty() {
        return;
    }
    let idx = (abs.len() * 99 / 100).min(abs.len() - 1);
    let (_, p99, _) = abs.select_nth_unstable(idx);
    let ref_level = (*p99 as f32).max(1.0);
    let gain = (target / ref_level).clamp(1.0, max_gain);
    if gain <= 1.05 {
        return;
    }
    const KNEE: f32 = 28_000.0;
    const CEIL: f32 = 32_767.0;
    let headroom = CEIL - KNEE;
    for s in pcm.iter_mut() {
        let x = *s as f32 * gain;
        let out = if x.abs() <= KNEE {
            x
        } else {
            let over = (x.abs() - KNEE) / headroom;
            x.signum() * (KNEE + headroom * over.tanh())
        };
        *s = out.clamp(-32768.0, 32767.0) as i16;
    }
}

/// Lifts quiet speech (whisper mode): scales 99th-percentile level near -3 dBFS, up to 8×.
pub fn boost(pcm: &mut [i16]) {
    apply_gain(pcm, 22_000.0, 8.0);
}

/// Gentle automatic gain for very quiet mics even when whisper mode is off (capped at 3×).
pub fn normalize_quiet(pcm: &mut [i16]) {
    apply_gain(pcm, 10_000.0, 3.0);
}

/// 16-bit mono WAV bytes.
pub fn wav(pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Decodes any audio or video file to 16 kHz mono PCM with ffmpeg.
pub fn decode_file(path: &std::path::Path) -> Result<Vec<i16>, String> {
    let out = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-ac", "1", "-ar", "16000", "-f", "s16le", "-"])
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() {
        return Err(format!("Couldn't read {}", path.display()));
    }
    Ok(out.stdout.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect())
}

/// Soft start / stop / error tones, synthesised once and played with `pw-play`.
pub fn blip(kind: &str) {
    let (freqs, ms): (&[f32], u32) = match kind {
        "start" => (&[660.0, 990.0], 70),
        "stop" => (&[990.0, 660.0], 70),
        "done" => (&[880.0], 55),
        _ => (&[330.0, 220.0], 110),
    };
    let path = crate::config::runtime_dir().join(format!("blip-{kind}.wav"));
    if !path.exists() {
        let mut pcm = Vec::new();
        for f in freqs {
            let n = RATE * ms / 1000;
            for i in 0..n {
                let t = i as f32 / RATE as f32;
                let env = (std::f32::consts::PI * i as f32 / n as f32).sin();
                pcm.push(((2.0 * std::f32::consts::PI * f * t).sin() * env * 5200.0) as i16);
            }
        }
        let _ = std::fs::create_dir_all(crate::config::runtime_dir());
        let _ = std::fs::write(&path, wav(&pcm));
    }
    let _ = Command::new("pw-play").arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Plays WAV bytes (read aloud).
pub fn play_wav(bytes: &[u8]) {
    let path = crate::config::runtime_dir().join("speech.wav");
    let _ = std::fs::create_dir_all(crate::config::runtime_dir());
    if std::fs::write(&path, bytes).is_ok() {
        let _ = Command::new("pw-play").arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

#[cfg(test)]
mod tidy_tests {
    use super::*;

    #[test]
    fn device_names_lose_their_plumbing() {
        assert_eq!(tidy("Ryzen HD Audio Controller Analog Stereo"), "Ryzen HD Audio");
        assert_eq!(tidy("Blue Yeti Analog Stereo"), "Blue Yeti");
        assert_eq!(tidy("Stereo"), "Stereo");
    }

    #[test]
    fn continuous_speech_is_never_rejected_as_silence() {
        // Constant speech RMS ~1500 across the whole clip (previously p10*3 = 4500 rejected it!).
        let pcm: Vec<i16> = (0..RATE as usize * 3).map(|i| if i % 2 == 0 { 1500 } else { -1500 }).collect();
        assert!(has_speech(&pcm));
    }

    #[test]
    fn speech_over_fan_hum_is_detected() {
        // 1s of fan noise (RMS 240), 0.5s of moderate speech (RMS 700), 1s of fan noise.
        let mut pcm = Vec::new();
        for i in 0..RATE as usize {
            pcm.push(if i % 2 == 0 { 240 } else { -240 });
        }
        for i in 0..(RATE as usize / 2) {
            pcm.push(if i % 2 == 0 { 700 } else { -700 });
        }
        for i in 0..RATE as usize {
            pcm.push(if i % 2 == 0 { 240 } else { -240 });
        }
        assert!(has_speech(&pcm));
        let trimmed = trim_silence(&pcm);
        // Should keep speech (0.5s) + 0.30s lead + 0.38s trail ≈ 1.18s (not chop speech, and shorter than 2.5s).
        assert!(trimmed.len() > RATE as usize && trimmed.len() < pcm.len());
    }

    #[test]
    fn pure_silence_is_rejected() {
        let quiet: Vec<i16> = vec![10; RATE as usize * 2];
        assert!(!has_speech(&quiet));
    }

    #[test]
    fn boost_ignores_single_key_click() {
        let mut pcm = vec![1200i16; RATE as usize];
        pcm[10] = 30_000; // loud key click
        boost(&mut pcm);
        // Normal speech samples should still be lifted significantly despite the single click.
        assert!(pcm[5000] > 6000);
    }
}
