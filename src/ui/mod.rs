//! The window: a rail of pages on the left, a slim bar of quick switches, and the page itself
//! on one dark stage.

pub mod kit;
pub mod overlay;
pub mod palette;
pub mod advanced;
pub mod brand;
pub mod fx;
pub mod extra;
pub mod landing;
pub mod hotkeys;
mod pages;
mod style;

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;

use rune::{AppHandle, Cx, El, Live, Spring, TextEdit, Tx, col, el, row, text};

use crate::config::{self, Config, Legacy};
use crate::engine::{Cmd, Phase};
use crate::{history, notes, providers, secrets, usage};
use kit::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Providers,
    Models,
    Cleanup,
    Style,
    Hotkeys,
    Overlay,
    Notes,
    History,
    Settings,
    /// Settings → Advanced (not in the dock).
    Advanced,
}

/// A snapshot scene: its name and how to put the window in that state.
pub type Scene = (&'static str, fn(&mut Ui));

/// What a toast's Undo button runs.
pub type Undo = Box<dyn Fn(&mut Ui)>;

pub const SCENES: &[Scene] = &[
    ("home", |s| {
        s.onboarding = false;
        s.page = Page::Home;
    }),
    ("style", |s| {
        s.onboarding = false;
        s.page = Page::Style;
        s.last_app = crate::context::App { class: "Slack".into(), title: "#echoscribe-dev - Slack".into() };
        style::select_rule(s, "slack");
    }),
    ("personalities", |s| {
        s.onboarding = false;
        s.page = Page::Style;
        s.style_tab = "Personalities";
        style::select_persona(s, "casual");
    }),
    ("actions", |s| {
        s.onboarding = false;
        s.page = Page::Style;
        s.style_tab = "Actions";
        style::select_action(s, "formal");
    }),
    ("snippets", |s| {
        s.onboarding = false;
        s.page = Page::Style;
        s.style_tab = "Snippets";
    }),
    ("command", |s| {
        s.onboarding = false;
        s.phase = Phase::Listening { model: "deepgram/nova-3".into(), near_cap: false, mode: crate::engine::Mode::Command(42), app: "Slack".into(), persona: "Casual chat".into(), locked: false, paused: false, code: false, phone: false };
        s.levels = (0..48).map(|i| (i as f32 * 0.7).sin().abs() * 0.8 + 0.1).collect();
    }),
    ("listening", |s| {
        s.onboarding = false;
        s.phase = Phase::Listening { model: "deepgram/nova-3".into(), near_cap: false, mode: crate::engine::Mode::Dictate, app: "Slack".into(), persona: "Casual chat".into(), locked: true, paused: false, code: false, phone: false };
        s.levels = (0..48).map(|i| (i as f32 * 0.7).sin().abs() * 0.8 + 0.1).collect();
    }),
    ("providers", |s| {
        s.onboarding = false;
        s.page = Page::Providers;
    }),
    ("models", |s| {
        s.onboarding = false;
        s.page = Page::Models;
    }),
    ("cleanup", |s| {
        s.onboarding = false;
        s.page = Page::Cleanup;
    }),
    ("hotkeys", |s| {
        s.onboarding = false;
        s.page = Page::Hotkeys;
    }),
    ("overlay", |s| {
        s.onboarding = false;
        s.page = Page::Overlay;
    }),
    ("history", |s| {
        s.onboarding = false;
        s.page = Page::History;
    }),
    ("settings", |s| {
        s.onboarding = false;
        s.page = Page::Settings;
    }),
    ("notes", |s| {
        s.onboarding = false;
        s.page = Page::Notes;
        extra::select_note(s, "scratch");
    }),
    ("jump", |s| {
        s.onboarding = false;
        s.jump_open = true;
    }),
    ("advanced", |s| {
        s.onboarding = false;
        advanced::open(s);
    }),
    ("onboarding", |s| s.onboarding = true),
    ("settings-writing", |s| {
        s.onboarding = false;
        s.page = Page::Settings;
        s.settings_tab = "Writing";
    }),
    ("settings-devices", |s| {
        s.onboarding = false;
        s.page = Page::Settings;
        s.settings_tab = "Devices";
    }),
    ("settings-privacy", |s| {
        s.onboarding = false;
        s.page = Page::Settings;
        s.settings_tab = "Privacy";
    }),
    ("settings-power", |s| {
        s.onboarding = false;
        s.page = Page::Settings;
        s.settings_tab = "Power";
    }),
    ("actions", |s| {
        s.onboarding = false;
        s.page = Page::Style;
        s.style_tab = "Actions";
    }),
    ("shortcuts", |s| {
        s.onboarding = false;
        s.shortcuts_open = true;
    }),
    ("hotkeys-recording", |s| {
        s.onboarding = false;
        s.page = Page::Hotkeys;
        s.cfg.hotkeys.insert("palette".into(), "ALT + SPACE".into());
        s.rec = Some(hotkeys::Rec::preview("command"));
    }),
];

/// The dock: what you use every day, then (after a divider) what you set up once.
pub const PAGES: [(Page, &str); 10] = [
    (Page::Home, "Home"),
    (Page::Style, "Style"),
    (Page::Cleanup, "Words"),
    (Page::Notes, "Notes"),
    (Page::History, "History"),
    (Page::Providers, "Providers"),
    (Page::Models, "Models"),
    (Page::Hotkeys, "Hotkeys"),
    (Page::Overlay, "Overlay"),
    (Page::Settings, "Settings"),
];
/// Pages before this index are the everyday group.
pub const DAILY: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub enum KeyState {
    Missing,
    Saved,
    Checking,
    Good(String),
    Bad(String),
}

pub struct KeyField {
    pub edit: TextEdit,
    pub state: KeyState,
    pub masked: Option<String>,
    pub editing: bool,
}

pub struct Ui {
    pub page: Page,
    pub light_live: Live<[f32; 2]>,
    pub cfg: Config,
    pub engine: Option<Sender<Cmd>>,
    pub handle: Option<AppHandle<Ui>>,
    pub phase: Phase,
    pub levels: Vec<f32>,
    pub keys: BTreeMap<&'static str, KeyField>,
    pub or_models: Vec<String>,
    pub or_state: String,
    pub model_tab: String,
    pub node: &'static str,
    pub word: TextEdit,
    pub alias: TextEdit,
    pub custom: TextEdit,
    pub history: Vec<history::Entry>,
    pub hist_sel: usize,
    pub search: TextEdit,
    pub legacy: Legacy,
    pub onboarding: bool,
    pub onboard_done: bool,
    pub toast: Option<(String, bool)>,
    pub held_key: bool,
    pub autostart: bool,
    pub overlay: Option<rune::OverlayHandle<overlay::OverlayState>>,
    pub style_tab: &'static str,
    pub last_app: crate::context::App,
    pub sel_rule: String,
    pub sel_persona: String,
    pub sel_action: String,
    pub f_name: TextEdit,
    pub f_class: TextEdit,
    pub f_title: TextEdit,
    pub p_name: TextEdit,
    pub p_prompt: TextEdit,
    pub p_raw: TextEdit,
    pub p_out: TextEdit,
    pub persona_try: Option<Result<String, String>>,
    pub a_name: TextEdit,
    pub a_prompt: TextEdit,
    pub n_trigger: TextEdit,
    pub n_text: TextEdit,
    pub live_text: String,
    pub suggestions: Vec<(String, u32)>,
    pub notes: Vec<notes::Note>,
    pub note_sel: String,
    pub note_title: TextEdit,
    pub note_body: TextEdit,
    pub jump_open: bool,
    pub jump_q: TextEdit,
    pub jump_sel: usize,
    pub onboard_step: u8,
    pub can_retry: bool,
    pub hist_app: String,
    pub hist_edit: TextEdit,
    pub hist_editing: bool,
    pub profile_name: TextEdit,
    pub m_phrase: TextEdit,
    pub m_cmd: TextEdit,
    pub l_bin: TextEdit,
    pub l_model: TextEdit,
    pub sync_edit: TextEdit,
    pub hook_edit: TextEdit,
    pub practice: TextEdit,
    pub usage: usage::Month,
    pub f_words: TextEdit,
    pub t_name: TextEdit,
    pub t_prompt: TextEdit,
    pub adv_tab: &'static str,
    pub net: Vec<crate::netlog::Call>,
    pub logs: Vec<String>,
    pub checks: Vec<crate::doctor::Check>,
    pub mics: Vec<crate::audio::Mic>,
    /// Background jobs in flight (the thin bar under the header).
    pub busy: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// What the toast's Undo button restores.
    pub undo: Option<Undo>,
    pub settings_tab: &'static str,
    pub shortcuts_open: bool,
    /// Hotkeys written and included (for the setup checklist), read on load.
    pub hotkeys_ok: bool,
    /// The shortcut being recorded on the Hotkeys page, while one is.
    pub rec: Option<hotkeys::Rec>,
    /// When the last words landed (the spark burst).
    pub landed_at: Option<std::time::Instant>,
    /// When the pointer last moved over the window (resting metal ripples for a moment after).
    pub last_move: std::time::Instant,
}

impl Ui {
    pub fn new() -> Ui {
        let cfg = Config::load();
        let legacy = config::read_legacy();
        let mut keys = BTreeMap::new();
        for p in secrets::PROVIDERS {
            let k = secrets::get(p);
            keys.insert(
                p,
                KeyField {
                    edit: TextEdit::new("").secure(),
                    state: if k.is_some() { KeyState::Saved } else { KeyState::Missing },
                    masked: k.as_deref().map(secrets::mask),
                    editing: false,
                },
            );
        }
        let onboarding = !cfg.onboarded && (!cfg.imported_legacy || secrets::PROVIDERS.iter().all(|p| !secrets::has(p)));
        Ui {
            page: Page::Home,
            light_live: Live::new([420.0 - 450.0, 160.0 - 450.0]),
            history: history::load(cfg.history_days),
            engine: None,
            handle: None,
            phase: Phase::Idle,
            levels: vec![0.0; 48],
            keys,
            or_models: Vec::new(),
            or_state: String::new(),
            model_tab: "All".into(),
            node: "asr",
            word: TextEdit::new(""),
            alias: TextEdit::new(""),
            custom: TextEdit::new(&cfg.cleanup.custom),
            hist_sel: 0,
            search: TextEdit::new(""),
            legacy,
            onboarding,
            onboard_done: false,
            toast: None,
            held_key: false,
            autostart: crate::autostart::enabled(),
            overlay: None,
            style_tab: "Apps",
            last_app: crate::engine::read_last_app(),
            sel_rule: String::new(),
            sel_persona: String::new(),
            sel_action: String::new(),
            f_name: TextEdit::new(""),
            f_class: TextEdit::new(""),
            f_title: TextEdit::new(""),
            p_name: TextEdit::new(""),
            p_prompt: TextEdit::new(""),
            p_raw: TextEdit::new(""),
            p_out: TextEdit::new(""),
            persona_try: None,
            a_name: TextEdit::new(""),
            a_prompt: TextEdit::new(""),
            n_trigger: TextEdit::new(""),
            n_text: TextEdit::new(""),
            live_text: String::new(),
            suggestions: Vec::new(),
            notes: notes::load(),
            note_sel: String::new(),
            note_title: TextEdit::new(""),
            note_body: TextEdit::new(""),
            jump_open: false,
            jump_q: TextEdit::new(""),
            jump_sel: 0,
            onboard_step: 0,
            can_retry: false,
            hist_app: String::new(),
            hist_edit: TextEdit::new(""),
            hist_editing: false,
            profile_name: TextEdit::new(""),
            m_phrase: TextEdit::new(""),
            m_cmd: TextEdit::new(""),
            l_bin: TextEdit::new(&cfg.local_bin),
            l_model: TextEdit::new(&cfg.local_model),
            sync_edit: TextEdit::new(&cfg.sync_dir),
            hook_edit: TextEdit::new(&cfg.post_hook),
            practice: TextEdit::new(""),
            usage: usage::load(),
            f_words: TextEdit::new(""),
            t_name: TextEdit::new(""),
            t_prompt: TextEdit::new(""),
            adv_tab: "Network",
            net: Vec::new(),
            logs: Vec::new(),
            checks: Vec::new(),
            mics: crate::audio::mics(),
            busy: Default::default(),
            undo: None,
            settings_tab: "Essentials",
            shortcuts_open: false,
            hotkeys_ok: hotkeys_ok(),
            rec: None,
            landed_at: None,
            last_move: std::time::Instant::now() - std::time::Duration::from_secs(60),
            cfg,
        }
    }

    /// Re-reads the config another process (or the engine) changed.
    pub fn reload(&mut self) {
        self.cfg = Config::load();
        self.suggestions = crate::learn::suggestions(&self.cfg);
        self.notes = notes::load();
        self.usage = usage::load();
        self.hotkeys_ok = hotkeys_ok();
        crate::theme::apply(self.cfg.follow_theme);
    }

    /// Saves the config and tells the engine to re-read it.
    pub fn commit(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.say(format!("Couldn't save settings: {e}"), false);
        }
        let _ = crate::sync::push(&self.cfg);
        self.send(Cmd::Reload);
    }

    pub fn send(&self, c: Cmd) {
        if let Some(e) = &self.engine {
            let _ = e.send(c);
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>, good: bool, _tx: &mut Tx) {
        self.say(msg, good);
    }

    /// A toast that goes away by itself, for places without a `Tx` (background results).
    pub fn say(&mut self, msg: impl Into<String>, good: bool) {
        let msg = msg.into();
        self.toast = Some((msg.clone(), good));
        self.undo = None;
        self.later(4000, move |s| {
            if s.toast.as_ref().is_some_and(|t| t.0 == msg) {
                s.toast = None;
            }
        });
    }

    /// A toast with an Undo button, for anything deleted: nothing asks "are you sure?", and
    /// nothing is lost to a misclick.
    pub fn toast_undo(&mut self, msg: impl Into<String>, undo: impl Fn(&mut Ui) + 'static) {
        let msg = msg.into();
        self.toast = Some((msg.clone(), true));
        self.undo = Some(Box::new(undo));
        self.later(7000, move |s| {
            if s.toast.as_ref().is_some_and(|t| t.0 == msg) {
                s.toast = None;
                s.undo = None;
            }
        });
    }

    /// Runs `apply` after `ms` on the UI thread (timers; not shown as activity).
    pub fn later(&self, ms: u64, apply: impl FnOnce(&mut Ui) + Send + 'static) {
        let Some(h) = self.handle.clone() else { return };
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            h.update(move |s, _| apply(s));
        });
    }

    /// Sends the overlay settings to the live overlay.
    pub fn push_overlay_prefs(&self) {
        if let Some(o) = &self.overlay {
            let prefs = self.cfg.overlay.clone();
            let keys = overlay::keys_of(&self.cfg);
            let top = prefs.position == "Top";
            o.set_edge(if top { rune::ScreenEdge::Top } else { rune::ScreenEdge::Bottom });
            o.update(move |st, _| {
                st.prefs = prefs;
                st.keys = keys;
            });
        }
    }

    /// Runs `work` on a thread and applies its result on the UI thread.
    pub fn background<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static, apply: impl FnOnce(&mut Ui, T) + Send + 'static) {
        let Some(h) = self.handle.clone() else { return };
        let busy = self.busy.clone();
        busy.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::thread::spawn(move || {
            let r = work();
            h.update(move |s, _| {
                busy.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                apply(s, r)
            });
        });
    }

    pub fn listening(&self) -> bool {
        matches!(self.phase, Phase::Listening { .. })
    }

    pub fn verify_key(&mut self, provider: &'static str) {
        let Some(k) = secrets::get(provider) else { return };
        if let Some(f) = self.keys.get_mut(provider) {
            f.state = KeyState::Checking;
        }
        self.background(
            move || providers::verify(provider, &k),
            move |s, r| {
                if let Some(f) = s.keys.get_mut(provider) {
                    f.state = match r {
                        Ok(n) => KeyState::Good(n),
                        Err(e) => KeyState::Bad(e),
                    };
                }
            },
        );
    }

    pub fn load_or_models(&mut self) {
        if !secrets::has("openrouter") || self.or_state == "loading" {
            return;
        }
        self.or_state = "loading".into();
        self.background(providers::openrouter_audio_models, |s, r| match r {
            Ok(v) => {
                s.or_state = format!("{} audio models", v.len());
                s.or_models = v;
            }
            Err(e) => s.or_state = e,
        });
    }
}

/// Audio files dropped anywhere on the window are transcribed into Notes.
fn on_drop(s: &mut Ui, files: &[std::path::PathBuf], tx: &mut Tx) {
    for f in files {
        s.send(Cmd::TranscribeFile(f.clone()));
    }
    let n = files.len();
    s.toast(format!("Transcribing {n} file{} into Notes", if n == 1 { "" } else { "s" }), true, tx);
}

/// Whether Hyprland loads EchoScribe's shortcuts (for the setup checklist and the Hotkeys page).
fn hotkeys_ok() -> bool {
    crate::hypr::installed()
}

/// Goes to a dock page the way the dock does (with its refreshes).
pub fn go(s: &mut Ui, p: Page) {
    hotkeys::cancel(s);
    if s.page == Page::Notes && p != Page::Notes {
        extra::flush_note(s);
    }
    s.page = p;
    match p {
        Page::History => s.history = history::load(s.cfg.history_days),
        Page::Models => s.load_or_models(),
        Page::Style => s.last_app = crate::engine::read_last_app(),
        Page::Cleanup => s.suggestions = crate::learn::suggestions(&s.cfg),
        Page::Notes => {
            s.notes = notes::load();
            if s.note_sel.is_empty() {
                extra::select_note(s, "scratch");
            }
        }
        Page::Settings => {
            s.usage = usage::load();
            s.mics = crate::audio::mics();
        }
        _ => {}
    }
}

/// Window keys nothing focused claimed: Ctrl K jump, Ctrl 1–0 dock pages, Ctrl , Settings,
/// ? the shortcut sheet, Escape closes whatever floats.
pub fn on_key(s: &mut Ui, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if s.rec.is_some() {
        return hotkeys::on_key(s, ev, tx);
    }
    if matches!(ev.key, rune::Key::Modifier { .. }) {
        return false;
    }
    if ev.is_command('k') {
        s.jump_open ^= true;
        s.shortcuts_open = false;
        s.jump_q.clear();
        s.jump_sel = 0;
        return true;
    }
    if ev.is_command(',') {
        go(s, Page::Settings);
        return true;
    }
    for (i, d) in ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'].into_iter().enumerate() {
        if ev.is_command(d) {
            go(s, PAGES[i].0);
            return true;
        }
    }
    if ev.key == rune::Key::Escape {
        if s.jump_open || s.shortcuts_open || s.toast.is_some() {
            s.jump_open = false;
            s.shortcuts_open = false;
            s.toast = None;
            s.undo = None;
            return true;
        }
        if s.page == Page::Advanced {
            go(s, Page::Settings);
            return true;
        }
        return false;
    }
    if ev.key == rune::Key::Text("?".into()) && !s.jump_open {
        s.shortcuts_open ^= true;
        return true;
    }
    false
}

/// The pointer only moves the pool of light (a `Live` value) and wakes the resting metal, which
/// the compositor reads each frame; nothing in the view depends on it, so the view isn't rebuilt.
fn on_move(s: &mut Ui, p: rune::PointerEvent, tx: &mut Tx) {
    s.light_live.set([p.window_x - 450.0 - RAIL - 20.0, p.window_y - 450.0 - 10.0]);
    s.last_move = std::time::Instant::now();
    tx.live_only();
}

const RAIL: f32 = 216.0;

fn status_of(s: &Ui) -> (Option<Color>, String) {
    match &s.phase {
        Phase::Listening { .. } => (Some(ember()), "Listening".to_string()),
        Phase::Transcribing { .. } => (Some(volt()), "Transcribing".to_string()),
        Phase::Cleaning { .. } => (Some(volt()), "Cleaning up".to_string()),
        Phase::Working { title, .. } => (Some(violet()), title.clone()),
        Phase::Notice(n) => (Some(warm()), n.clone()),
        Phase::Error(e) => (Some(bad()), e.clone()),
        _ if !s.cfg.enabled => (None, "Dictation is off".to_string()),
        _ => (Some(ok()), "Ready".to_string()),
    }
}

/// The left rail: the mark, the pages (everyday first, then set-up-once), and what the app is
/// doing right now.
fn rail(s: &Ui) -> El {
    // The rail is a fader: plain names, and one bead of liquid chrome that slides down a thin
    // track to the page you're on.
    const ROW: f32 = 36.0;
    const HEAD: f32 = 30.0;
    const BREAK: f32 = 18.0;
    let at = PAGES.iter().position(|(p, _)| *p == s.page || (*p == Page::Settings && s.page == Page::Advanced)).unwrap_or(0);
    let y_of = |i: usize| HEAD + i as f32 * ROW + if i >= DAILY { BREAK + HEAD } else { 0.0 };
    let item = |i: usize, p: Page, name: &'static str| {
        let on = i == at;
        row()
            .key(format!("dock-{name}"))
            .role("tab")
            .label(name)
            .checked(on)
            .w_full()
            .h(ROW)
            .pl(34.0)
            .pr(10.0)
            .items_center()
            .radius(ROW / 2.0)
            .hover(white(0.04))
            .press_scale(0.97)
            .on_press(move |s: &mut Ui| go(s, p))
            .child(text(name).font(rune::TextStyle::new(14.0, if on { 600.0 } else { 450.0 }).tracking(-0.1)).color(if on { ink() } else { ink3() }).grow(1.0))
            .child(text(format!("{}", (i + 1) % 10)).font(mono(10.5)).color(if on { ember() } else { c("#3E3D45") }))
    };
    let head = |t: &str| row().h(HEAD).pl(34.0).items_center().child(label(t));
    let total = y_of(PAGES.len() - 1) + ROW;
    let mut nav = col().key("dock").role("tablist").w_full().focus_group();
    // The track, lit from the top down to the bead.
    nav = nav
        .child(el().w(2.0).h(total - HEAD - 12.0).radius(1.0).fill(white(0.06)).absolute(14.0, HEAD + 6.0).inert())
        .child(el().key("fader-lit").w(2.0).h(y_of(at) + ROW / 2.0 - HEAD - 6.0).radius(1.0).fill(ember()).linear_gradient(0.0, [(0.0, ember()), (1.0, ember().alpha(0.0))]).absolute(14.0, HEAD + 6.0).motion(MORPH).inert())
        .child(
            el().key("fader-bead")
                .size(18.0, 18.0)
                .radius(9.0)
                .fill(c("#C9CACF"))
                .box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 18.0, spread: 0.0, color: ember().alpha(0.75), inset: false })
                .box_shadow(rune::Shadow { x: 0.0, y: 3.0, blur: 6.0, spread: 0.0, color: black(0.6), inset: false })
                .absolute(6.0, y_of(at) + (ROW - 18.0) / 2.0)
                .motion(Spring::new(0.45, 0.32))
                .inert()
                .child(fx_layer(fx::METAL, [0.0, 0.0, 0.0, 0.0]).radius(9.0)),
        );
    nav = nav.child(head("Every day"));
    for (i, (p, name)) in PAGES.into_iter().enumerate() {
        if i == DAILY {
            nav = nav.child(head("Set up once").mt(BREAK));
        }
        nav = nav.child(item(i, p, name));
    }

    let hint = match &s.phase {
        Phase::Listening { locked: true, .. } => "tap to send",
        Phase::Listening { .. } => "release to send",
        _ if !s.cfg.enabled => "dictation is off",
        _ => "hold to talk",
    };
    let state = row().key("rail-state").w_full().h(40.0).px(10.0).gap(8.0).items_center().child(keycap(&crate::hypr::pretty(&s.cfg, "dictate"), s.listening(), s.cfg.enabled).h(26.0)).child(text(hint).font(small()).color(ink3()));
    let find = row()
        .key("find")
        .role("button")
        .label("Find anything (Ctrl K)")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(9.0)
        .items_center()
        .radius(18.0)
        .fill(c("#0D0D10"))
        .border(1.0, white(0.06))
        .hover(white(0.04))
        .press_scale(0.97)
        .on_press(|s: &mut Ui| {
            s.jump_open = true;
            s.jump_q.clear();
            s.jump_sel = 0;
        })
        .child(el().size(10.0, 10.0).radius(5.0).border(1.5, ink3()))
        .child(text("Find anything").font(small()).color(ink3()).grow(1.0))
        .child(text("Ctrl K").font(mono(10.5)).color(faint()));

    col()
        .key("rail")
        .w(RAIL)
        .h_full()
        .px(6.0)
        .pt(12.0)
        .pb(4.0)
        .gap(18.0)
        .child(
            row()
                .key("brand")
                .h(40.0)
                .pl(4.0)
                .gap(11.0)
                .items_center()
                .on_press(|s: &mut Ui| go(s, Page::Home))
                .child(
                    // The badge: the mark on dark glass, in a rim of chrome, with an ember under it.
                    row()
                        .size(36.0, 36.0)
                        .center()
                        .radius(11.0)
                        .fill(c("#121215"))
                        .radial_gradient([0.5, 1.1], 26.0, [(0.0, ember().alpha(0.55)), (1.0, Color::TRANSPARENT)])
                        .box_shadow(rune::Shadow { x: 0.0, y: 6.0, blur: 18.0, spread: 0.0, color: ember().alpha(0.28), inset: false })
                        .child(fx_layer(fx::METAL, [0.0, 2.0, 0.0, 0.0]).radius(11.0))
                        .child(brand::mark(22.0, c("#FFF4EA"), true)),
                )
                .child(text("EchoScribe").font(rune::TextStyle::new(16.0, 650.0).tracking(-0.3)).color(ink())),
        )
        .child(find)
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(nav))
        .child(state)
}

/// A small pill in the top bar for a quick switch; lit when on.
fn mode_chip(key: &str, name: &str, on: bool, label_text: &str, f: fn(&mut Ui)) -> El {
    row()
        .key(key.to_string())
        .role("switch")
        .label(label_text.to_string())
        .checked(on)
        .h(30.0)
        .px(12.0)
        .gap(7.0)
        .items_center()
        .radius(15.0)
        .fill(if on { ember().alpha(0.14) } else { Color::TRANSPARENT })
        .border(1.0, if on { ember().alpha(0.45) } else { Color::TRANSPARENT })
        .hover(white(0.06))
        .press_scale(0.96)
        .on_press(move |s: &mut Ui| {
            f(s);
            // The engine saves the switch; read it back a moment later (a timer, so the busy
            // line doesn't flicker for it).
            s.later(150, |s| s.reload());
        })
        .child(el().size(6.0, 6.0).radius(3.0).fill(if on { ember() } else { faint() }))
        .child(text(name.to_string()).font(rune::TextStyle::new(12.0, 500.0)).color(if on { ink() } else { ink2() }))
}

/// What colour of light a page lives in.
fn page_light(p: Page) -> (f32, Color) {
    match p {
        Page::Home | Page::Overlay | Page::Providers => (fx::EMBER, ember()),
        Page::Style => (fx::VIOLET, violet()),
        Page::Cleanup => (fx::MINT, ok()),
        Page::History | Page::Models => (fx::VOLT, volt()),
        _ => (fx::CREAM, amber()),
    }
}

/// The console: a capsule of glass floating over the page. On the left, what the app is doing
/// and a meter that moves with your voice; on the right, the three switches you flip mid-day.
fn topbar(s: &Ui) -> El {
    let name = PAGES.iter().find(|(p, _)| *p == s.page).map(|(_, n)| *n).unwrap_or("Advanced");
    let pinned = s.cfg.persona_mode != "auto";
    let voice = if pinned { s.cfg.persona(&s.cfg.persona_mode).name } else { "Voice by app".to_string() };
    let (dot, status) = status_of(s);
    let listening = s.listening();
    let mut meter = row().key("meter").h(18.0).gap(2.0).items_center();
    for l in s.levels.iter().rev().take(14).rev() {
        meter = meter.child(el().w(2.0).h(3.0 + if listening { l * 15.0 } else { 0.0 }).radius(1.0).fill(if listening { ember() } else { white(0.16) }).motion(Spring::new(0.12, 0.0)));
    }
    // One quiet line: what the app is doing and a meter on the left, the three mid-day
    // switches on the right. No box, so the page's headline is the only header.
    row()
        .key("header")
        .w_full()
        .h(56.0)
        .pl(36.0)
        .pr(28.0)
        .gap(10.0)
        .items_center()
        .child(led(dot))
        .child(text(status).font(rune::TextStyle::new(12.5, 600.0)).color(ink()).max_lines(1).max_w(360.0))
        .child(meter)
        .child(text(name).font(small()).color(faint()).grow(1.0).ml(6.0))
        .child(mode_chip("persona-chip", &voice, pinned, "Cycle personality", |s: &mut Ui| s.send(Cmd::Persona("next".into()))))
        .child(mode_chip("hinglish-chip", "Hinglish", s.cfg.hinglish, "Toggle Hinglish", |s: &mut Ui| s.send(Cmd::Hinglish)))
        .child(mode_chip(
            "code-chip",
            match s.cfg.code_mode.as_str() {
                "on" => "Code · everywhere",
                "off" => "Code · off",
                _ => "Code · editors",
            },
            s.cfg.code_mode == "on",
            "Cycle code mode",
            |s: &mut Ui| s.send(Cmd::Code),
        ))
}

/// A hairline of light under the bar while anything works in the background.
fn busy_bar(s: &Ui) -> El {
    let n = s.busy.load(std::sync::atomic::Ordering::Relaxed);
    let bar = el().key("busy").w_full().h(1.0);
    if n == 0 {
        return bar;
    }
    bar.radial_gradient([0.5, 0.5], 600.0, [(0.0, ember().alpha(0.95)), (0.6, ember().alpha(0.3)), (1.0, Color::TRANSPARENT)]).looping(rune::LoopSpec::opacity(1.1, 0.0, 0.25, 1.0))
}

use rune::Color;

pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    cue_reset();
    // A soft pool of light that follows the pointer across the stage.
    let glow = el()
        .key("light")
        .size(900.0, 900.0)
        .absolute(0.0, 0.0)
        .radial_gradient([0.5, 0.5], 450.0, [(0.0, warm().alpha(0.05)), (0.4, warm().alpha(0.018)), (1.0, Color::TRANSPARENT)])
        .live_offset(s.light_live.smooth(Spring::new(0.5, 0.0)))
        .inert();
    let page = match s.page {
        Page::Home => col().child(extra::home_banner(s)).child(pages::home(s, cx)).child(extra::setup_card(s, cx).mt(24.0)),
        Page::Notes => extra::notes_page(s, cx),
        Page::Providers => pages::providers(s, cx),
        Page::Models => pages::models(s, cx),
        Page::Cleanup => pages::cleanup(s, cx),
        Page::Style => style::page(s, cx),
        Page::Hotkeys => pages::hotkeys(s, cx),
        Page::Overlay => pages::overlay_page(s, cx),
        Page::History => extra::history_page(s, cx),
        Page::Settings => extra::settings(s, cx),
        Page::Advanced => advanced::page(s, cx),
    };
    // The page is a rounded slab set into the chassis, framed by a hairline of liquid metal
    // that ripples when the pointer moves. No straight seams anywhere.
    let main = col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(26.0)
        .fill(c("#0C0C0F"))
        .gradient(c("#111114"), c("#0A0A0C"))
        .box_shadow(rune::Shadow { x: 0.0, y: 20.0, blur: 50.0, spread: 0.0, color: black(0.6), inset: false })
        .clip_rounded(26.0)
        .child(
            // The page's own weather: two pools of its colour and a slow aurora across the top.
            el().key(format!("air-{:?}", s.page))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radial_gradient([0.12, 0.0], [620.0, 420.0], [(0.0, page_light(s.page).1.alpha(0.2)), (0.55, page_light(s.page).1.alpha(0.04)), (1.0, Color::TRANSPARENT)])
                .transition(rune::Transition::opacity())
                .inert()
                .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radial_gradient([0.95, 1.0], [560.0, 380.0], [(0.0, violet().alpha(0.1)), (1.0, Color::TRANSPARENT)]).inert())
                .child(fx_layer(fx::GRAIN, [0.03, 0.0, 0.0, 0.0])),
        )
        .child(glow)
        .child(topbar(s))
        .child(busy_bar(s))
        .child(
            col()
                .key("scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec { stick_bottom: false })
                .child(col().key(format!("page-{:?}", s.page)).w_full().max_w(1120.0).self_center().px(36.0).pt(16.0).pb(56.0).gap(32.0).transition(rune::Transition::opacity()).child(page)),
        )
        .child(fx_layer(fx::METAL, [0.0, 1.2, 0.0, 0.0]).radius(26.0));
    let mut root = row()
        .key("stage")
        .w_full()
        .h_full()
        .fill(c("#050506"))
        .padding(10.0)
        .gap(10.0)
        .clip_rounded(0.0)
        .on_pointer_move_local(on_move)
        .on_drop_files(on_drop)
        .child(rail(s))
        .child(main);
    if let Some((msg, good)) = &s.toast {
        root = root.child(
            row()
                .key("toast")
                .pin(None, None, Some(24.0), Some(24.0))
                .gap(10.0)
                .items_center()
                .pl(14.0)
                .pr(10.0)
                .py(10.0)
                .radius(14.0)
                .fill(c("#17171B"))
                .gradient(c("#1D1D22"), c("#141417"))
                .border(1.0, if *good { white(0.1) } else { bad().alpha(0.35) })
                .shadow(16.0, 40.0, black(0.65))
                .transition(rune::Transition::offset(0.0, 12.0))
                .on_press(|s: &mut Ui| s.toast = None)
                .child(led(Some(if *good { ok() } else { bad() })))
                .child(text(msg.clone()).font(rune::TextStyle::new(13.0, 400.0)).color(ink()).max_w(380.0).wrap())
                .child(if s.undo.is_some() {
                    row()
                        .key("toast-undo")
                        .role("button")
                        .label("Undo")
                        .h(26.0)
                        .px(10.0)
                        .ml(6.0)
                        .center()
                        .radius(8.0)
                        .fill(ember().alpha(0.14))
                        .hover(ember().alpha(0.24))
                        .on_press(|s: &mut Ui| {
                            if let Some(f) = s.undo.take() {
                                f(s);
                            }
                            s.toast = None;
                        })
                        .child(text("Undo").font(rune::TextStyle::new(12.5, 600.0)).color(amber()))
                } else {
                    el()
                }),
        );
    }
    if s.onboarding {
        root = root.child(extra::onboarding(s, cx));
    }
    if s.jump_open {
        root = root.child(extra::jump(s));
    }
    if s.shortcuts_open {
        root = root.child(extra::shortcuts(s));
    }
    root
}

/// What the window's effects need besides each slot's own data.
pub fn mood(s: &Ui) -> fx::Mood {
    fx::Mood { landed: fx::since(s.landed_at), calm: s.cfg.reduce_motion, stir: s.last_move.elapsed().as_secs_f32() < 1.6 || !matches!(s.phase, Phase::Idle) }
}
