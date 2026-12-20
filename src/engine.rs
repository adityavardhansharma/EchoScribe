//! The dictation engine: one thread that owns the recorder and the phase, fed by hotkey commands
//! over IPC, the UI, and the phone microphone. Slow network work runs on worker threads that
//! report back through the same channel.
//!
//! Modes:
//! - Dictate (Right Ctrl): cleaned up in the app's personality and inserted. Double-tap Right
//!   Ctrl for hands-free; press again to send. Spoken commands ("delete that", "press enter",
//!   "make that shorter", "run deploy") run instead of typing.
//! - Command (Right Alt): with text selected, the instruction is applied to it; with nothing
//!   selected, it writes new text (with the clipboard as the message you may be replying to).
//! - Note (Super Ctrl N): into EchoScribe's scratchpad, no app needed.
//! - Long-form (Super Ctrl L): a long recording saved as a note with a summary.
//! - Template: speak, and a template (status update, PR description…) shapes it.
//! - Actions: one-press transforms of the selection (or the clipboard), chains included.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio::{self, Recorder};
use crate::config::{AppRule, Config, Macro, Personality, runtime_dir};
use crate::context::{self, App};
use crate::live::{Stream, Streamed};
use crate::output::Landed;
use crate::spec::Speculator;
use crate::voicecmd::{self, VoiceCmd};
use crate::{a11y, applog, dictionary, format, history, learn, notes, output, phone, providers, secrets};

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Dictate,
    /// Editing a selection of this many words.
    Command(usize),
    Write,
    Note,
    Long,
    Template(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Listening { model: String, near_cap: bool, mode: Mode, app: String, persona: String, locked: bool, paused: bool, code: bool, phone: bool },
    Transcribing { model: String },
    Cleaning { engine: String, persona: String },
    /// Command mode, an action, a summary or a file at work.
    Working { title: String, detail: String },
    Done { text: String, latency_ms: u64, copied: bool, languages: String, app: String, unsure: Vec<String> },
    Error(String),
    /// A brief flash: personality switched, undo, a hint, a macro waiting for confirmation.
    Notice(String),
}

impl Phase {
    pub fn bar_state(&self) -> &'static str {
        match self {
            Phase::Listening { .. } => "recording",
            Phase::Transcribing { .. } | Phase::Cleaning { .. } | Phase::Working { .. } => "transcribing",
            _ => "idle",
        }
    }
}

pub enum Cmd {
    /// Start dictating with an explicit model, a slot (`alt`, `indic`) or the default.
    Start { model: Option<String>, slot: Option<String> },
    Stop,
    Toggle { model: Option<String>, slot: Option<String> },
    /// Right Alt pressed (true) or released (false).
    Command(bool),
    Action(String),
    Template(String),
    /// Toggle a scratchpad dictation.
    Note,
    /// Toggle a long-form recording.
    Long,
    /// `next`, `auto` or a personality id.
    Persona(String),
    Profile(String),
    Incognito,
    Undo,
    Retry,
    /// Read the selection (or the last dictation) aloud.
    Speak,
    Cancel,
    Reload,
    /// The UI's Test button: listen for `secs`, then stop.
    Test(u32),
    TranscribeFile(std::path::PathBuf),
    /// A phone started streaming audio (mode: dictate, edit, note).
    Remote { reader: Box<dyn std::io::Read + Send>, mode: String },
    /// Pause or resume the recording.
    Pause,
    /// Type the last dictation again where the cursor is now.
    PasteLast,
    /// Swap the last cleaned-up dictation for exactly what was heard.
    UndoCleanup,
    Hinglish,
    /// Cycle code mode: auto → on → off.
    Code,
    /// Press a key (from the phone).
    Key(String),
    /// Insert text held in the landing pad.
    Insert(String),
    // Internal.
    Cap,
    Report(Phase),
    ArmMacro(Macro),
    /// Boxed: a failed recording is large, and every other command shares the enum's size.
    Keep(Box<Failed>),
    Finished(Result<(history::Entry, Landed), String>),
}

pub struct Hooks {
    pub phase: Box<dyn Fn(&Phase) + Send + Sync>,
    pub level: Box<dyn Fn(f32, f32) + Send + Sync>,
    /// Live words while listening.
    pub live: Box<dyn Fn(String) + Send + Sync>,
    /// Text with nowhere to go (no window or no text field focused): shown in the landing pad.
    pub landing: Box<dyn Fn(String) + Send + Sync>,
}

/// The last dictation as heard and as typed, for "undo cleanup".
static LAST_RAW: Mutex<Option<(String, String)>> = Mutex::new(None);

pub fn spawn(hooks: Hooks) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let me = tx.clone();
    std::thread::Builder::new().name("echoscribe-engine".into()).spawn(move || run(rx, me, hooks)).expect("engine thread");
    tx
}

fn write_state(s: &str) {
    let dir = runtime_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("state"), format!("{s}\n"));
}

/// Where the last dictation started, for the Apps page's "right now" card.
pub fn write_last_app(app: &App) {
    let dir = runtime_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("last-app"), format!("{}\n{}\n", app.class, app.title));
}

pub fn read_last_app() -> App {
    let s = std::fs::read_to_string(runtime_dir().join("last-app")).unwrap_or_default();
    let mut l = s.lines();
    App { class: l.next().unwrap_or("").to_string(), title: l.next().unwrap_or("").to_string() }
}

/// What a recording is for, captured when it starts.
#[derive(Clone)]
pub struct Ctx {
    app: App,
    rule: AppRule,
    persona: Personality,
    mode: Mode,
    selection: String,
    caret: Option<a11y::Caret>,
    screen: Arc<Mutex<Vec<String>>>,
    spec: Option<Arc<Speculator>>,
    /// Code mode: casing and symbol words, project names as hints, the code prompt.
    code: bool,
    /// Project names gathered while you speak (code mode).
    dev: Arc<Mutex<Vec<String>>>,
}

/// A dictation that failed, kept for Retry.
pub struct Failed {
    pcm: Vec<i16>,
    model: String,
    ctx: Ctx,
}

struct Rec {
    rec: Recorder,
    model: String,
    since: Instant,
    ctx: Ctx,
    locked: bool,
    stream: Option<Arc<Stream>>,
    paused: bool,
    /// Audio comes from EchoConnect.
    phone: bool,
}

fn listening(r: &Rec, near_cap: bool) -> Phase {
    Phase::Listening {
        model: r.model.clone(),
        near_cap,
        mode: r.ctx.mode.clone(),
        app: r.ctx.rule.name.clone(),
        persona: r.ctx.persona.name.clone(),
        locked: r.locked,
        paused: r.paused,
        code: r.ctx.code,
        phone: r.phone,
    }
}

fn apply_settings(cfg: &Config) {
    providers::set_local(&cfg.local_bin, &cfg.local_model);
    audio::set_mic(&cfg.mic);
    phone::set_flags(cfg.hinglish, &cfg.code_mode);
    audio::set_preroll(cfg.preroll);
    history::set_encrypt(cfg.encrypt_history);
    if cfg.caret_context {
        a11y::start();
    }
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn run(rx: Receiver<Cmd>, me: Sender<Cmd>, hooks: Hooks) {
    let mut cfg = Config::load();
    apply_settings(&cfg);
    let mut live: Option<Rec> = None;
    let mut phase = Phase::Idle;
    let mut settle: Option<Instant> = None;
    let mut cap_warned = false;
    let mut last_tap: Option<Instant> = None;
    let mut tail_gate: Option<Arc<audio::TailGate>> = None;
    let mut failed: VecDeque<Failed> = VecDeque::new();
    let mut armed: Option<(Macro, Instant)> = None;
    let hooks = Arc::new(hooks);
    {
        let h = hooks.clone();
        audio::on_silent_mic(move || {
            applog::warn("no sound from the microphone in the first second");
            (h.live)("No sound from the microphone. Check the input in Settings → Microphone.".into());
        });
    }
    write_state("idle");
    let set = |p: Phase, phase: &mut Phase| {
        write_state(p.bar_state());
        (hooks.phase)(&p);
        *phase = p;
    };
    let flash = |msg: String, phase: &mut Phase, settle: &mut Option<Instant>| {
        set(Phase::Notice(msg), phase);
        *settle = Some(Instant::now() + Duration::from_millis(1600));
    };
    loop {
        let wait = match (settle, &live) {
            (Some(t), _) => t.saturating_duration_since(Instant::now()),
            (None, Some(_)) => Duration::from_millis(250),
            _ => Duration::from_secs(3600),
        };
        let cmd = match rx.recv_timeout(wait) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if settle.is_some_and(|t| Instant::now() >= t) {
            settle = None;
            if matches!(phase, Phase::Done { .. } | Phase::Error(_) | Phase::Notice(_)) {
                set(Phase::Idle, &mut phase);
            }
        }
        if let Some(r) = &live {
            let cap = if r.ctx.mode == Mode::Long { cfg.longform_minutes * 60 } else { cfg.max_seconds };
            if !cap_warned && cap as f32 - r.since.elapsed().as_secs_f32() <= 10.0 {
                cap_warned = true;
                set(listening(r, true), &mut phase);
            }
        }
        let Some(cmd) = cmd else { continue };

        // Starts a recording; shared by every mode and source.
        let begin = |mode: Mode, mut model: String, locked: bool, source: Option<Box<dyn std::io::Read + Send>>, phase: &mut Phase, live: &mut Option<Rec>, settle: &mut Option<Instant>, tail_gate: &mut Option<Arc<audio::TailGate>>, cfg: &Config| {
            if !cfg.enabled {
                output::notify("Dictation is off", "Turn it on in EchoScribe settings.");
                return;
            }
            if let Some(g) = tail_gate.take() {
                g.cancel();
            }
            let app = context::active_app();
            write_last_app(&app);
            let rule = cfg.rule_for(&app.class, &app.title);
            let mut persona = if matches!(mode, Mode::Note | Mode::Long) { cfg.persona(&cfg.default_persona) } else { cfg.persona_for(&rule) };
            // The Hinglish switch overrides every personality's language.
            if cfg.hinglish {
                persona.language = "Hinglish".into();
            }
            if (cfg.route_indic || cfg.hinglish) && persona.language == "Hinglish" && model == cfg.model && mode == Mode::Dictate {
                model = cfg.indic_model.clone();
            }
            let code = cfg.code_for(&rule) && matches!(mode, Mode::Dictate | Mode::Write);
            // "Phone" picked as the microphone: EchoConnect streams it.
            let mut source = source;
            let mut from_phone = source.is_some();
            if source.is_none() && cfg.mic == "phone" {
                match phone::capture() {
                    Some(r) => {
                        source = Some(r);
                        from_phone = true;
                    }
                    None => {
                        applog::warn("phone microphone picked but no phone is connected; using this laptop's");
                        (hooks.live)("Phone not connected · using this laptop's microphone".into());
                    }
                }
            }
            if rule.local_only {
                model = "local/whisper".into();
            }
            let levels = hooks.clone();
            let started = Instant::now();
            let cap_tx = me.clone();
            let words: Vec<String> = cfg.words.iter().map(|w| w.word.clone()).chain(rule.words.iter().cloned()).collect();
            let spec = (cfg.speculate && cfg.live_text && mode == Mode::Dictate && rule.cleanup && cfg.cleanup.runs_after(&model))
                .then(|| Arc::new(Speculator::new(cfg.clone(), persona.clone(), rule.clone(), if cfg.share_title { format!("Window title: {}", app.title) } else { String::new() }, code)));
            let stream = if cfg.live_text && !rule.local_only {
                let provider = providers::provider_of(&model);
                let (lh, sp) = (hooks.clone(), spec.clone());
                let on_text = move |finals: &str, shown: String| {
                    if let Some(s) = &sp {
                        s.on_finals(finals);
                    }
                    (lh.live)(shown);
                };
                match provider {
                    "deepgram" => secrets::get("deepgram").map(|k| Arc::new(Stream::start_deepgram(k, providers::model_of(&model), &words, on_text))),
                    "sarvam" => secrets::get("sarvam").map(|k| Arc::new(Stream::start_sarvam(k, providers::model_of(&model), cfg.hinglish || persona.language == "Hinglish", on_text))),
                    _ => None,
                }
            } else {
                None
            };
            let feed = stream.clone().map(|s| Box::new(move |pcm: &[i16]| s.push(pcm)) as Box<dyn Fn(&[i16]) + Send>);
            let max = if mode == Mode::Long { cfg.longform_minutes * 60 } else { cfg.max_seconds };
            let on_level = move |l| (levels.level)(l, started.elapsed().as_secs_f32());
            let on_cap = move || drop(cap_tx.send(Cmd::Cap));
            let rec = match source {
                Some(r) => Ok(Recorder::from_reader(r, max, on_level, on_cap, feed)),
                None => Recorder::start(max, on_level, on_cap, feed),
            };
            match rec {
                Ok(rec) => {
                    *settle = None;
                    if cfg.sounds {
                        audio::blip("start");
                    }
                    // Start background helpers only after the mic is already capturing.
                    providers::warm(providers::provider_of(&model));
                    providers::warm(providers::provider_of(&cfg.cleanup.engine));
                    providers::warm(providers::provider_of(&cfg.assistant));
                    let dev: Arc<Mutex<Vec<String>>> = Default::default();
                    if code {
                        let (d2, dirs) = (dev.clone(), cfg.project_dirs.clone());
                        std::thread::spawn(move || *d2.lock().unwrap() = context::dev_terms(&dirs));
                    }
                    let screen: Arc<Mutex<Vec<String>>> = Default::default();
                    if cfg.screen_context && mode == Mode::Dictate {
                        let s2 = screen.clone();
                        std::thread::spawn(move || *s2.lock().unwrap() = context::screen_terms());
                    }
                    let r = Rec { rec, model, since: started, ctx: Ctx { app, rule, persona, mode, selection: String::new(), caret: None, screen, spec, code, dev }, locked, stream, paused: false, phone: from_phone };
                    set(listening(&r, false), phase);
                    *live = Some(r);
                }
                Err(e) => {
                    applog::warn(format!("microphone failed to start: {e}"));
                    set(Phase::Error(format!("Microphone: {e}")), phase);
                    *settle = Some(Instant::now() + Duration::from_secs(3));
                }
            }
        };

        // Stops the recording and hands it to a worker (with a post-release tail so the final word isn't clipped).
        let finish = |r: Rec, is_cap: bool, phase: &mut Phase, cfg: &Config, last_tap: &mut Option<Instant>, tail_gate: &mut Option<Arc<audio::TailGate>>| {
            let held = r.since.elapsed();
            audio::set_paused(false);
            if held.as_millis() < cfg.min_ms as u128 {
                if r.phone {
                    phone::release();
                }
                r.rec.cancel();
                if r.ctx.mode == Mode::Dictate {
                    *last_tap = Some(Instant::now());
                }
                drop(r.stream.map(|s| Arc::try_unwrap(s).ok().map(Stream::finish)));
                set(Phase::Idle, phase);
                return;
            }
            if cfg.sounds {
                audio::blip("stop");
            }
            set(Phase::Transcribing { model: r.model.clone() }, phase);
            let gate = audio::TailGate::new();
            *tail_gate = Some(gate.clone());
            let tail_ms = if is_cap { 0 } else { cfg.release_tail_ms.min(800) };
            let (cfg2, me2) = (cfg.clone(), me.clone());
            std::thread::spawn(move || {
                let is_phone = r.phone;
                let mut pcm = r.rec.stop_with_tail(tail_ms, Some(&gate), move || {
                    if is_phone {
                        phone::release();
                    }
                });
                if pcm.len() < (audio::RATE / 5) as usize {
                    drop(r.stream.map(|s| Arc::try_unwrap(s).ok().map(Stream::finish)));
                    let _ = me2.send(Cmd::Report(Phase::Idle));
                    return;
                }
                let streamed = r.stream.and_then(|s| Arc::try_unwrap(s).ok()).and_then(Stream::finish);
                // Silence in, invented text out: when streaming produced nothing (or wasn't used),
                // check VAD before making a batch upload. Always keep the audio for Retry.
                if cfg2.silence_guard && streamed.is_none() {
                    if !audio::has_speech(&pcm) {
                        applog::info(format!("skipped {:.1} s with no speech", audio::seconds(&pcm)));
                        let _ = me2.send(Cmd::Keep(Box::new(Failed { pcm, model: r.model.clone(), ctx: r.ctx.clone() })));
                        let _ = me2.send(Cmd::Report(Phase::Notice("Didn't hear any speech · Retry keeps the audio".into())));
                        return;
                    }
                    pcm = audio::trim_silence(&pcm);
                }
                if cfg2.whisper_boost {
                    audio::boost(&mut pcm);
                } else {
                    audio::normalize_quiet(&mut pcm);
                }
                let res = process(&cfg2, &r.model, &pcm, &r.ctx, streamed, &me2);
                if res.is_err() {
                    let _ = me2.send(Cmd::Keep(Box::new(Failed { pcm, model: r.model.clone(), ctx: r.ctx.clone() })));
                }
                let _ = me2.send(Cmd::Finished(res));
            });
        };

        match cmd {
            Cmd::Reload => {
                cfg = Config::load();
                secrets::forget();
                apply_settings(&cfg);
            }
            Cmd::Start { model, slot } => {
                if let Some((m, at)) = armed.take() && at.elapsed() < Duration::from_secs(4) {
                    run_macro(&m, &cfg);
                    flash(format!("Ran “{}”", m.phrase), &mut phase, &mut settle);
                    continue;
                }
                if let Some(r) = live.as_mut() {
                    // A press while hands-free is the "send" press.
                    if r.locked {
                        r.locked = false;
                        let _ = me.send(Cmd::Stop);
                    }
                    continue;
                }
                let model = model.unwrap_or_else(|| cfg.model_for_slot(slot.as_deref().unwrap_or("")));
                let locked = last_tap.is_some_and(|t| t.elapsed() < Duration::from_millis(500));
                last_tap = None;
                begin(Mode::Dictate, model, locked, None, &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                cap_warned = false;
                // Read the caret now; recording is already running. Ignore stale AT-SPI focus
                // belonging to a different app than Hyprland's active window.
                if cfg.caret_context {
                    let active_class = live.as_ref().map(|r| r.ctx.app.class.clone()).unwrap_or_default();
                    let caret = a11y::caret().filter(|c| c.matches_window(&active_class));
                    if caret.as_ref().is_some_and(|c| c.password) {
                        if let Some(r) = live.take() {
                            r.rec.cancel();
                        }
                        set(Phase::Error("That's a password field. Not dictating into it.".into()), &mut phase);
                        settle = Some(Instant::now() + Duration::from_secs(2));
                        continue;
                    }
                    if let Some(r) = live.as_mut() {
                        r.ctx.caret = caret;
                    }
                }
            }
            Cmd::Toggle { model, slot } => {
                if let Some(r) = live.take() {
                    finish(r, false, &mut phase, &cfg, &mut last_tap, &mut tail_gate);
                } else {
                    let model = model.unwrap_or_else(|| cfg.model_for_slot(slot.as_deref().unwrap_or("")));
                    begin(Mode::Dictate, model, false, None, &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                    cap_warned = false;
                }
            }
            Cmd::Note | Cmd::Long => {
                if let Some(r) = live.take() {
                    finish(r, false, &mut phase, &cfg, &mut last_tap, &mut tail_gate);
                } else {
                    let mode = if matches!(cmd, Cmd::Note) { Mode::Note } else { Mode::Long };
                    let model = cfg.model.clone();
                    begin(mode, model, true, None, &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                    cap_warned = false;
                }
            }
            Cmd::Template(id) => {
                if live.is_some() {
                    continue;
                }
                if !cfg.templates.iter().any(|t| t.id == id) {
                    flash(format!("No template called {id}"), &mut phase, &mut settle);
                    continue;
                }
                let model = cfg.model.clone();
                begin(Mode::Template(id), model, true, None, &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                cap_warned = false;
            }
            Cmd::Remote { reader, mode } => {
                if live.is_some() {
                    continue;
                }
                let m = match mode.as_str() {
                    "note" => Mode::Note,
                    "command" | "edit" | "write" => Mode::Write,
                    _ => Mode::Dictate,
                };
                let model = cfg.model.clone();
                begin(m.clone(), model, true, Some(reader), &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                cap_warned = false;
                // Edit from the phone: change what's selected on the laptop.
                if m == Mode::Write {
                    let group = live.as_ref().map(|r| r.ctx.rule.group.clone()).unwrap_or_default();
                    let sel = context::selected_text(&group);
                    if let Some(r) = live.as_mut() {
                        if !sel.trim().is_empty() {
                            r.ctx.mode = Mode::Command(sel.split_whitespace().count());
                            r.ctx.selection = sel;
                        }
                        let p = listening(r, false);
                        set(p, &mut phase);
                    }
                }
            }
            Cmd::Command(true) => {
                if live.is_some() {
                    continue;
                }
                let model = cfg.model.clone();
                begin(Mode::Write, model, false, None, &mut phase, &mut live, &mut settle, &mut tail_gate, &cfg);
                cap_warned = false;
                let Some(group) = live.as_ref().map(|r| r.ctx.rule.group.clone()) else { continue };
                // The recording is already running; now read what's selected.
                let sel = context::selected_text(&group);
                if sel.trim().is_empty() && !cfg.write_mode {
                    if let Some(r) = live.take() {
                        r.rec.cancel();
                    }
                    set(Phase::Error("Select some text first".into()), &mut phase);
                    settle = Some(Instant::now() + Duration::from_secs(2));
                    continue;
                }
                if let Some(r) = live.as_mut() {
                    if !sel.trim().is_empty() {
                        r.ctx.mode = Mode::Command(sel.split_whitespace().count());
                        r.ctx.selection = sel;
                    } else if cfg.reply_context {
                        r.ctx.selection = context::clipboard().unwrap_or_default();
                    }
                    let p = listening(r, false);
                    set(p, &mut phase);
                }
            }
            Cmd::Test(secs) => {
                if live.is_none() {
                    let _ = me.send(Cmd::Start { model: None, slot: None });
                    let me2 = me.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(secs as u64));
                        let _ = me2.send(Cmd::Stop);
                    });
                }
            }
            Cmd::Stop | Cmd::Command(false) | Cmd::Cap => {
                let is_cap = matches!(cmd, Cmd::Cap);
                if live.as_ref().is_some_and(|r| r.locked && !is_cap) {
                    // Releases do nothing while hands-free; the next press sends.
                    continue;
                }
                if let Some(r) = live.take() {
                    finish(r, is_cap, &mut phase, &cfg, &mut last_tap, &mut tail_gate);
                }
            }
            Cmd::Retry => {
                if live.is_some() {
                    continue;
                }
                let Some(f) = failed.pop_back() else {
                    flash("Nothing to retry".into(), &mut phase, &mut settle);
                    continue;
                };
                set(Phase::Transcribing { model: f.model.clone() }, &mut phase);
                let (cfg2, me2) = (cfg.clone(), me.clone());
                std::thread::spawn(move || {
                    let res = process(&cfg2, &f.model, &f.pcm, &f.ctx, None, &me2);
                    if res.is_err() {
                        let _ = me2.send(Cmd::Keep(Box::new(f)));
                    }
                    let _ = me2.send(Cmd::Finished(res));
                });
            }
            Cmd::Keep(f) => {
                failed.push_back(*f);
                while failed.len() > 3 {
                    failed.pop_front();
                }
            }
            Cmd::Action(id) => {
                if live.is_some() {
                    continue;
                }
                let Some(action) = cfg.actions.iter().find(|a| a.id == id || a.name.eq_ignore_ascii_case(&id)).cloned() else {
                    set(Phase::Error(format!("No action called {id}")), &mut phase);
                    settle = Some(Instant::now() + Duration::from_secs(2));
                    continue;
                };
                let (cfg2, me2) = (cfg.clone(), me.clone());
                set(Phase::Working { title: action.name.clone(), detail: "reading selection".into() }, &mut phase);
                std::thread::spawn(move || {
                    let res = run_action(&cfg2, &action, &me2);
                    let _ = me2.send(Cmd::Finished(res));
                });
            }
            Cmd::Speak => {
                let (cfg2, me2) = (cfg.clone(), me.clone());
                set(Phase::Working { title: "Reading aloud".into(), detail: String::new() }, &mut phase);
                std::thread::spawn(move || {
                    let app = context::active_app();
                    let rule = cfg2.rule_for(&app.class, &app.title);
                    let mut text = context::selected_text(&rule.group);
                    if text.trim().is_empty() {
                        text = output::last_text();
                    }
                    let res = if text.trim().is_empty() {
                        Err("Select some text to read aloud".to_string())
                    } else {
                        providers::speak(&text, &cfg2.tts_voice).map(|wav| audio::play_wav(&wav))
                    };
                    let _ = me2.send(Cmd::Report(match res {
                        Ok(()) => Phase::Notice("Reading aloud".into()),
                        Err(e) => Phase::Error(e),
                    }));
                });
                settle = Some(Instant::now() + Duration::from_secs(3));
            }
            Cmd::TranscribeFile(path) => {
                let (cfg2, me2) = (cfg.clone(), me.clone());
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                set(Phase::Working { title: "Transcribing file".into(), detail: name.clone() }, &mut phase);
                std::thread::spawn(move || {
                    let res = transcribe_file(&cfg2, &path);
                    let _ = me2.send(Cmd::Report(match res {
                        Ok(_) => Phase::Notice(format!("{name} → Notes")),
                        Err(e) => Phase::Error(e),
                    }));
                });
                settle = Some(Instant::now() + Duration::from_secs(4));
            }
            Cmd::Persona(which) => {
                let ids: Vec<String> = std::iter::once("auto".to_string()).chain(cfg.personalities.iter().map(|p| p.id.clone())).collect();
                cfg.persona_mode = if which == "next" {
                    let i = ids.iter().position(|x| *x == cfg.persona_mode).unwrap_or(0);
                    ids[(i + 1) % ids.len()].clone()
                } else if ids.contains(&which) {
                    which
                } else {
                    "auto".into()
                };
                let _ = cfg.save();
                let name = if cfg.persona_mode == "auto" { "By app".to_string() } else { cfg.persona(&cfg.persona_mode).name };
                if live.is_none() {
                    flash(format!("Personality · {name}"), &mut phase, &mut settle);
                }
            }
            Cmd::Profile(name) => {
                if cfg.apply_profile(&name) {
                    let _ = cfg.save();
                    flash(format!("Profile · {name}"), &mut phase, &mut settle);
                } else {
                    flash(format!("No profile called {name}"), &mut phase, &mut settle);
                }
            }
            Cmd::Incognito => {
                cfg.incognito ^= true;
                let _ = cfg.save();
                flash(if cfg.incognito { "Incognito · nothing is kept".into() } else { "Incognito off".into() }, &mut phase, &mut settle);
            }
            Cmd::ArmMacro(m) => {
                flash(format!("Press {} to run “{}”", crate::hypr::pretty(&cfg, "dictate"), m.phrase), &mut phase, &mut settle);
                settle = Some(Instant::now() + Duration::from_secs(4));
                armed = Some((m, Instant::now()));
            }
            Cmd::Undo => {
                if live.is_some() {
                    continue;
                }
                let n = output::undo_last();
                flash(if n == 0 { "Nothing to undo here".into() } else { format!("Removed the last dictation ({n} characters)") }, &mut phase, &mut settle);
            }
            Cmd::Pause => {
                if let Some(r) = live.as_mut() {
                    r.paused = !r.paused;
                    audio::set_paused(r.paused);
                    let p = listening(r, false);
                    set(p, &mut phase);
                }
            }
            Cmd::PasteLast => {
                if live.is_some() {
                    continue;
                }
                let mut text = output::last_text();
                if text.trim().is_empty() {
                    text = history::load(cfg.history_days).into_iter().find(|e| !e.text.trim().is_empty() && e.mode != "Voice command").map(|e| e.text).unwrap_or_default();
                }
                if text.trim().is_empty() {
                    flash("Nothing dictated yet".into(), &mut phase, &mut settle);
                    continue;
                }
                let app = context::active_app();
                let rule = cfg.rule_for(&app.class, &app.title);
                match output::deliver(&text, &rule, cfg.restore_clipboard, false, cfg.paste_over) {
                    Ok(_) => flash("Pasted the last dictation".into(), &mut phase, &mut settle),
                    Err(e) => flash(e, &mut phase, &mut settle),
                }
            }
            Cmd::UndoCleanup => {
                if live.is_some() {
                    continue;
                }
                let Some((raw, typed)) = LAST_RAW.lock().unwrap().clone() else {
                    flash("Nothing to restore".into(), &mut phase, &mut settle);
                    continue;
                };
                if raw.trim() == typed.trim() {
                    flash("Cleanup didn't change anything".into(), &mut phase, &mut settle);
                    continue;
                }
                let n = output::undo_last();
                if n == 0 {
                    // Not in the same window any more: put it on the clipboard instead.
                    output::copy(&raw);
                    flash("Copied what was heard · paste it with Ctrl V".into(), &mut phase, &mut settle);
                    continue;
                }
                let app = context::active_app();
                let rule = cfg.rule_for(&app.class, &app.title);
                let _ = output::deliver(&raw, &rule, cfg.restore_clipboard, false, cfg.paste_over);
                *LAST_RAW.lock().unwrap() = Some((raw.clone(), raw));
                flash("Restored exactly what was heard".into(), &mut phase, &mut settle);
            }
            Cmd::Hinglish => {
                cfg.hinglish ^= true;
                let _ = cfg.save();
                phone::set_flags(cfg.hinglish, &cfg.code_mode);
                flash(if cfg.hinglish { "Hinglish on · Indic model, Latin script".into() } else { "Hinglish off".into() }, &mut phase, &mut settle);
            }
            Cmd::Code => {
                cfg.code_mode = match cfg.code_mode.as_str() {
                    "auto" => "on",
                    "on" => "off",
                    _ => "auto",
                }
                .into();
                let _ = cfg.save();
                phone::set_flags(cfg.hinglish, &cfg.code_mode);
                let label = match cfg.code_mode.as_str() {
                    "on" => "Code mode on everywhere",
                    "off" => "Code mode off",
                    _ => "Code mode in editors and terminals",
                };
                flash(label.into(), &mut phase, &mut settle);
            }
            Cmd::Key(k) => output::press(&k),
            Cmd::Insert(text) => {
                let app = context::active_app();
                let rule = cfg.rule_for(&app.class, &app.title);
                if let Err(e) = output::deliver(&text, &rule, cfg.restore_clipboard, false, cfg.paste_over) {
                    flash(e, &mut phase, &mut settle);
                }
            }
            Cmd::Cancel => {
                if let Some(g) = tail_gate.take() {
                    g.cancel();
                }
                if live.as_ref().is_some_and(|r| r.phone) {
                    phone::release();
                }
                audio::set_paused(false);
                if let Some(r) = live.take() {
                    r.rec.cancel();
                }
                armed = None;
                set(Phase::Idle, &mut phase);
            }
            Cmd::Report(p) => {
                if !matches!(phase, Phase::Listening { .. }) {
                    let timed = matches!(p, Phase::Notice(_) | Phase::Error(_));
                    set(p, &mut phase);
                    if timed {
                        settle = Some(Instant::now() + Duration::from_millis(2200));
                    }
                }
            }
            Cmd::Finished(r) => {
                if let Ok((e, _)) = &r && !cfg.incognito && e.mode != "Voice command" {
                    history::append(e);
                    learn::observe(&e.text);
                }
                if cfg.sounds {
                    audio::blip(if r.is_ok() { "done" } else { "error" });
                }
                if matches!(phase, Phase::Listening { .. }) {
                    continue;
                }
                match r {
                    Ok((e, landed)) => {
                        if landed == Landed::Held {
                            (hooks.landing)(e.text.clone());
                        }
                        set(
                            Phase::Done {
                                text: match landed {
                                    Landed::Saved => "Saved to Notes".into(),
                                    Landed::Held => "Nowhere to type · it's in the landing pad".into(),
                                    _ => e.text.clone(),
                                },
                                latency_ms: e.latency_ms,
                                copied: landed == Landed::Copied,
                                languages: e.languages.clone(),
                                app: e.app.clone(),
                                unsure: e.unsure.clone(),
                            },
                            &mut phase,
                        );
                        settle = Some(Instant::now() + Duration::from_millis(if e.unsure.is_empty() { 1700 } else { 3200 }));
                    }
                    Err(msg) => {
                        applog::warn(format!("dictation failed: {msg}"));
                        output::notify("EchoScribe", &format!("{msg}\n{} retries.", crate::hypr::pretty(&cfg, "retry")));
                        set(Phase::Error(msg), &mut phase);
                        settle = Some(Instant::now() + Duration::from_millis(3600));
                    }
                }
            }
        }
    }
}

fn run_macro(m: &Macro, cfg: &Config) {
    if cfg.incognito {
        return;
    }
    let _ = std::process::Command::new("sh").args(["-c", &m.command]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// A whole utterance that names a snippet ("my signature", "insert my signature").
fn snippet(cfg: &Config, heard: &str) -> Option<String> {
    let n = norm(heard);
    let n = ["insert ", "paste ", "type ", "snippet "].iter().find_map(|p| n.strip_prefix(p)).unwrap_or(&n).to_string();
    cfg.snippets.iter().find(|s| norm(&s.trigger) == n).map(|s| s.text.replace("\\n", "\n"))
}

/// "…, send it" or "…, send message" at the end: strip it and press Enter after typing.
/// Bare "send" is intentionally NOT stripped so sentences like "tell me what to send" stay intact.
fn split_send(text: &str) -> (String, bool) {
    let t = text.trim_end().trim_end_matches(['.', '!', ',']);
    for tail in ["send it", "send message"] {
        if t.len() >= tail.len() {
            let idx = t.len() - tail.len();
            if t.is_char_boundary(idx) && t.as_bytes()[idx..].eq_ignore_ascii_case(tail.as_bytes()) && (idx == 0 || !t[..idx].ends_with(char::is_alphanumeric)) {
                let cut = t[..idx].trim_end().trim_end_matches(',').trim_end();
                return (cut.to_string(), true);
            }
        }
    }
    (text.to_string(), false)
}

#[allow(clippy::too_many_arguments)]
fn entry(model: &str, ctx: &Ctx, mode: &str, text: &str, raw: &str, cleanup: &str, languages: &str, pcm: &[i16], t: Instant, fixes: Vec<String>, landed: Landed, unsure: Vec<String>) -> history::Entry {
    history::Entry {
        at: history::now(),
        text: text.trim_end().to_string(),
        raw: raw.to_string(),
        model: model.to_string(),
        cleanup: cleanup.to_string(),
        languages: languages.to_string(),
        seconds: audio::seconds(pcm),
        latency_ms: t.elapsed().as_millis() as u64,
        fixes,
        copied: landed == Landed::Copied,
        app: ctx.app.label(),
        group: ctx.rule.group.clone(),
        persona: ctx.persona.name.clone(),
        mode: mode.to_string(),
        unsure,
    }
}

/// What was heard, fitted to the cursor the same way the cleaned text was.
fn a11y_fit(ctx: &Ctx, raw: &str) -> String {
    match &ctx.caret {
        Some(c) => a11y::fit(raw, &c.before),
        None => raw.to_string(),
    }
}

/// Context handed to the cleanup model: window title, terms on screen, text before the cursor.
fn context_for(cfg: &Config, ctx: &Ctx) -> String {
    let mut c = String::new();
    let dev = ctx.dev.lock().unwrap().clone();
    if ctx.code && !dev.is_empty() {
        c.push_str(&format!("Project names (repository, branch, files): {}\n", dev.join(", ")));
    }
    if cfg.share_title && !ctx.app.title.is_empty() {
        c.push_str(&format!("Window title: {}\n", ctx.app.title));
    }
    let terms = ctx.screen.lock().unwrap().clone();
    if !terms.is_empty() {
        c.push_str(&format!("Names visible on screen: {}\n", terms.join(", ")));
    }
    if let Some(caret) = &ctx.caret {
        let tail: String = caret.before.chars().rev().take(160).collect::<Vec<_>>().into_iter().rev().collect();
        if !tail.trim().is_empty() {
            c.push_str(&format!("Text just before the cursor (continue from it naturally): {tail}\n"));
        }
    }
    c
}

/// Runs a post-dictation hook with the text on stdin and details in the environment.
fn hook(cfg: &Config, e: &history::Entry) {
    if cfg.post_hook.trim().is_empty() || cfg.incognito {
        return;
    }
    let mut c = std::process::Command::new("sh");
    c.args(["-c", &cfg.post_hook])
        .env("ECHOSCRIBE_APP", &e.app)
        .env("ECHOSCRIBE_GROUP", &e.group)
        .env("ECHOSCRIBE_PERSONA", &e.persona)
        .env("ECHOSCRIBE_MODE", &e.mode)
        .env("ECHOSCRIBE_MODEL", &e.model)
        .env("ECHOSCRIBE_RAW", &e.raw)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Ok(mut child) = c.spawn() {
        if let Some(mut s) = child.stdin.take() {
            let _ = std::io::Write::write_all(&mut s, e.text.as_bytes());
        }
        std::thread::spawn(move || drop(child.wait()));
    }
}

/// After inserting, look again in a few seconds: a correction you made teaches a word.
fn watch_edits(cfg: &Config, inserted: &str) {
    if !cfg.learn_edits || !cfg.caret_context || cfg.incognito {
        return;
    }
    let ins = inserted.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        if let Some(c) = a11y::caret() {
            learn::observe_edit(&ins, &c.before);
        }
    });
}

fn process(cfg: &Config, model: &str, pcm: &[i16], ctx: &Ctx, streamed: Option<Streamed>, me: &Sender<Cmd>) -> Result<(history::Entry, Landed), String> {
    let t = Instant::now();
    let mut words: Vec<String> = cfg.words.iter().map(|w| w.word.clone()).chain(ctx.rule.words.iter().cloned()).collect();
    if ctx.code {
        words.extend(ctx.dev.lock().unwrap().iter().cloned());
    }
    let (heard, used) = match streamed {
        Some(s) => (providers::Heard::new(s.text, s.languages), model.to_string()),
        None => providers::transcribe_any(cfg, model, pcm, &words, ctx.rule.local_only)?,
    };
    if heard.text.trim().is_empty() {
        return Err("Couldn't hear that. Try again.".into());
    }
    let unsure = heard.unsure(cfg.unsure_below as f32 / 100.0);
    // The deterministic pass: phantoms, spoken punctuation, backtracking, numbers, addresses,
    // spelling, code casing. Not for edits, where the words are an instruction.
    let is_whisper = used.contains("whisper") || providers::provider_of(&used) == "local";
    let heard = if matches!(ctx.mode, Mode::Dictate | Mode::Note | Mode::Long) {
        let f = format::apply(&heard.text, &cfg.format_opts(ctx.code, is_whisper));
        if !f.spelled.is_empty() && !cfg.incognito {
            learn::observe_spelled(&f.spelled);
        }
        if f.text.trim().is_empty() {
            return Err("Only silence came back. Nothing typed.".into());
        }
        providers::Heard { text: f.text, ..heard }
    } else {
        heard
    };
    let will_clean = ctx.rule.cleanup && cfg.cleanup.runs_after(&used);
    let hinglish_by_cleanup = will_clean && cfg.cleanup.rules.hinglish && ctx.persona.language != "English";
    let mut raw = heard.text.clone();
    // Cleanup already writes Hinglish; romanize only when nothing else will.
    if cfg.cleanup.rules.hinglish && ctx.persona.language != "English" && providers::has_devanagari(&raw) && !hinglish_by_cleanup {
        raw = providers::romanize_hindi(&raw);
    }
    let title = cfg.share_title.then_some(ctx.app.title.as_str());
    // No window, or focus on a bare window rather than a field: hold the text in the landing
    // pad instead of typing it into nothing.
    let nowhere = ctx.app.class.is_empty() || ctx.caret.as_ref().is_some_and(|c| c.nowhere);
    let deliver = |text: &str, send: bool| if nowhere { Ok(Landed::Held) } else { output::deliver(text, &ctx.rule, cfg.restore_clipboard, send, cfg.paste_over) };

    match &ctx.mode {
        Mode::Command(n) => {
            let _ = me.send(Cmd::Report(Phase::Working { title: "Editing selection".into(), detail: format!("{n} words · “{}”", raw.chars().take(48).collect::<String>()) }));
            let out = providers::edit(cfg, &ctx.selection, &raw, &ctx.persona, &ctx.rule)?;
            let landed = deliver(&out, false)?;
            return Ok((entry(&used, ctx, "Command", &out, &raw, "assistant", &heard.languages, pcm, t, Vec::new(), landed, unsure), landed));
        }
        Mode::Write => {
            let _ = me.send(Cmd::Report(Phase::Working { title: "Writing".into(), detail: format!("“{}”", raw.chars().take(56).collect::<String>()) }));
            let replying = (!ctx.selection.trim().is_empty()).then_some(ctx.selection.as_str());
            let out = providers::write(cfg, &raw, &ctx.persona, &ctx.rule, title, replying)?;
            let landed = deliver(&out, false)?;
            return Ok((entry(&used, ctx, "Write", &out, &raw, "assistant", &heard.languages, pcm, t, Vec::new(), landed, unsure), landed));
        }
        Mode::Template(id) => {
            let tpl = cfg.templates.iter().find(|x| &x.id == id).cloned().ok_or("Template is gone")?;
            let _ = me.send(Cmd::Report(Phase::Working { title: tpl.name.clone(), detail: "shaping what you said".into() }));
            let out = providers::template(cfg, &tpl, &raw, &ctx.persona, &ctx.rule)?;
            let landed = deliver(&out, false)?;
            return Ok((entry(&used, ctx, &tpl.name, &out, &raw, "assistant", &heard.languages, pcm, t, Vec::new(), landed, unsure), landed));
        }
        Mode::Note => {
            let text = if cfg.cleanup.engine != "off" {
                let _ = me.send(Cmd::Report(Phase::Cleaning { engine: cfg.cleanup.engine.clone(), persona: ctx.persona.name.clone() }));
                providers::cleanup(cfg, &raw, &heard.languages, &ctx.persona, &AppRule { group: "Notes".into(), markdown: true, ..AppRule::default() }, "", None).unwrap_or(raw.clone())
            } else {
                raw.clone()
            };
            let (text, fixes) = dictionary::apply(&text, &cfg.words, cfg.fuzzy);
            notes::append_scratch(&text);
            let fixes = fixes.iter().map(|f| format!("{} → {} ({}%)", f.heard, f.word, f.score)).collect();
            return Ok((entry(&used, ctx, "Note", &text, &heard.text, &cfg.cleanup.engine, &heard.languages, pcm, t, fixes, Landed::Saved, unsure), Landed::Saved));
        }
        Mode::Long => {
            let _ = me.send(Cmd::Report(Phase::Working { title: "Summarizing".into(), detail: format!("{:.0} min recording", audio::seconds(pcm) / 60.0) }));
            let summary = providers::summarize(cfg, &raw).unwrap_or_default();
            let (day, time) = history::when(history::now());
            let body = if summary.is_empty() { format!("## Transcript\n\n{raw}") } else { format!("{summary}\n\n## Transcript\n\n{raw}") };
            notes::add(&format!("Recording · {day} {time}"), &body, "long");
            return Ok((entry(&used, ctx, "Long-form", &summary, &raw, "assistant", &heard.languages, pcm, t, Vec::new(), Landed::Saved, unsure), Landed::Saved));
        }
        Mode::Dictate => {}
    }

    // Spoken commands.
    let macro_phrases: Vec<String> = cfg.macros.iter().map(|m| m.phrase.clone()).collect();
    if cfg.voice_commands && let Some(vc) = voicecmd::parse(&raw, &macro_phrases) {
        let done = |what: &str| Ok((entry(&used, ctx, "Voice command", what, &raw, "", "", pcm, t, Vec::new(), Landed::Done, Vec::new()), Landed::Done));
        match vc {
            VoiceCmd::Undo => {
                let n = output::undo_last();
                return done(&format!("Removed {n} characters"));
            }
            VoiceCmd::Key(k) => {
                output::press(k);
                return done(&format!("Pressed {k}"));
            }
            VoiceCmd::SelectLast => {
                output::select_last();
                return done("Selected the last dictation");
            }
            VoiceCmd::EditLast(instr) if output::has_recent_insertion() => {
                let last = output::last_text();
                if !last.trim().is_empty() {
                    let _ = me.send(Cmd::Report(Phase::Working { title: "Changing the last dictation".into(), detail: instr.clone() }));
                    output::select_last();
                    let out = providers::edit(cfg, &last, &instr, &ctx.persona, &ctx.rule)?;
                    let landed = deliver(&out, false)?;
                    return Ok((entry(&used, ctx, "Command", &out, &raw, "assistant", "", pcm, t, Vec::new(), landed, Vec::new()), landed));
                }
            }
            VoiceCmd::EditLast(_) => {}
            VoiceCmd::Macro(phrase) => {
                let Some(m) = cfg.macros.iter().find(|m| norm(&m.phrase) == phrase).cloned() else {
                    return Err(format!("No macro called “{phrase}”"));
                };
                if m.confirm {
                    let _ = me.send(Cmd::ArmMacro(m));
                } else {
                    run_macro(&m, cfg);
                }
                return done(&format!("Macro {phrase}"));
            }
            VoiceCmd::Speak => {
                let _ = me.send(Cmd::Speak);
                return done("Read aloud");
            }
        }
    }

    if let Some(text) = snippet(cfg, &raw) {
        let landed = deliver(&text, false)?;
        return Ok((entry(&used, ctx, "Snippet", &text, &raw, "snippet", &heard.languages, pcm, t, Vec::new(), landed, Vec::new()), landed));
    }
    let (spoken, key) = if cfg.voice_commands { voicecmd::trailing_key(&raw) } else { (raw.clone(), None) };
    let (spoken, send) = if ctx.rule.auto_send { split_send(&spoken) } else { (spoken, false) };
    let mut text = spoken.clone();
    let mut cleaned_with = "off".to_string();
    if will_clean {
        let _ = me.send(Cmd::Report(Phase::Cleaning { engine: cfg.cleanup.engine.clone(), persona: ctx.persona.name.clone() }));
        let cleaned = match ctx.spec.as_ref().and_then(|s| s.finish(&spoken)) {
            Some(c) => Ok(c),
            None => providers::cleanup(cfg, &spoken, &heard.languages, &ctx.persona, &ctx.rule, &context_for(cfg, ctx), None),
        };
        match cleaned {
            Ok(c) => {
                text = c;
                cleaned_with = cfg.cleanup.engine.clone();
            }
            Err(e) => {
                applog::warn(format!("cleanup skipped: {e}"));
                if providers::has_devanagari(&text) && cfg.cleanup.rules.hinglish {
                    text = providers::romanize_hindi(&text);
                }
            }
        }
    }
    let (fixed, fixes) = dictionary::apply(&text, &cfg.words, cfg.fuzzy);
    let mut text = fixed;
    if let Some(c) = &ctx.caret {
        text = a11y::fit(&text, &c.before);
    } else if cfg.add_space && !send && !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
    let landed = deliver(&text, send || key == Some("Return"))?;
    if let Some(k) = key.filter(|k| *k != "Return" && landed != Landed::Held) {
        output::press(k);
    }
    if matches!(landed, Landed::Typed | Landed::Pasted) {
        *LAST_RAW.lock().unwrap() = Some((a11y_fit(ctx, &spoken), text.clone()));
    }
    watch_edits(cfg, &text);
    let fixes = fixes.iter().map(|f| format!("{} → {} ({}%)", f.heard, f.word, f.score)).collect();
    let e = entry(&used, ctx, if send { "Dictate · sent" } else { "Dictate" }, &text, &heard.text, &cleaned_with, &heard.languages, pcm, t, fixes, landed, unsure);
    hook(cfg, &e);
    Ok((e, landed))
}

fn run_action(cfg: &Config, action: &crate::config::Action, me: &Sender<Cmd>) -> Result<(history::Entry, Landed), String> {
    let t = Instant::now();
    let app = context::active_app();
    let rule = cfg.rule_for(&app.class, &app.title);
    let persona = (!action.personality.is_empty()).then(|| cfg.persona(&action.personality));
    let mut sel = context::selected_text(&rule.group);
    let mut from_clipboard = false;
    if sel.trim().is_empty() && cfg.action_clipboard {
        sel = context::clipboard().unwrap_or_default();
        from_clipboard = true;
    }
    if sel.trim().is_empty() {
        return Err(format!("{}: select some text first", action.name));
    }
    let mut steps = vec![action.clone()];
    steps.extend(action.chain.iter().filter_map(|id| cfg.actions.iter().find(|a| &a.id == id).cloned()));
    let mut out = sel.clone();
    for (i, step) in steps.iter().enumerate() {
        let _ = me.send(Cmd::Report(Phase::Working { title: step.name.clone(), detail: if steps.len() > 1 { format!("step {} of {}", i + 1, steps.len()) } else { format!("{} words", out.split_whitespace().count()) } }));
        out = providers::action(cfg, step, &out, persona.as_ref(), &rule)?;
    }
    // Clipboard text has nowhere to be replaced; it goes back on the clipboard.
    let output_mode = if from_clipboard { "Copy" } else { action.output.as_str() };
    let landed = match output_mode {
        "Copy" => {
            output::copy(&out);
            Landed::Copied
        }
        "Below" => {
            output::press("Right");
            output::deliver(&format!("\n\n{out}"), &rule, cfg.restore_clipboard, false, cfg.paste_over)?
        }
        _ => output::deliver(&out, &rule, cfg.restore_clipboard, false, cfg.paste_over)?,
    };
    let ctx = Ctx { app, rule, persona: persona.unwrap_or_default(), mode: Mode::Dictate, selection: sel.clone(), caret: None, screen: Default::default(), spec: None, code: false, dev: Default::default() };
    Ok((entry("", &ctx, &action.name, &out, &sel, "assistant", "", &[], t, Vec::new(), landed, Vec::new()), landed))
}

/// Transcribes an audio or video file in 10-minute pieces and saves it as a note with a summary.
pub fn transcribe_file(cfg: &Config, path: &std::path::Path) -> Result<String, String> {
    let pcm = audio::decode_file(path)?;
    let words: Vec<String> = cfg.words.iter().map(|w| w.word.clone()).collect();
    let mut text = String::new();
    for chunk in pcm.chunks((audio::RATE * 600) as usize) {
        let (h, _) = providers::transcribe_any(cfg, &cfg.model, chunk, &words, false)?;
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(h.text.trim());
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "File".into());
    let summary = if audio::seconds(&pcm) > 90.0 { providers::summarize(cfg, &text).unwrap_or_default() } else { String::new() };
    let body = if summary.is_empty() { text.clone() } else { format!("{summary}\n\n## Transcript\n\n{text}") };
    notes::add(&name, &body, "file");
    Ok(text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn send_it_is_stripped() {
        assert_eq!(super::split_send("see you at 5, send it."), ("see you at 5".to_string(), true));
        assert_eq!(super::split_send("let me know what to send"), ("let me know what to send".to_string(), false));
        assert_eq!(super::split_send("I will resend"), ("I will resend".to_string(), false));
        assert_eq!(super::split_send("İletişim, send it."), ("İletişim".to_string(), true));
    }
}
