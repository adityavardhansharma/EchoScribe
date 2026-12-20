//! EchoScribe: hold Right Ctrl, speak, it writes.
//!
//! One binary. `echoscribe daemon` runs the app (engine, overlay, settings window, IPC);
//! `echoscribe start|stop|toggle|cancel|open|quit` are what the Hyprland binds call.

mod a11y;
mod appicon;
mod applog;
mod audio;
mod autostart;
mod config;
mod context;
mod dictionary;
mod doctor;
mod engine;
mod format;
mod history;
mod hypr;
mod ipc;
mod learn;
mod live;
mod md;
mod netlog;
mod notes;
mod output;
mod phone;
mod providers;
mod redact;
mod secrets;
mod spec;
mod sync;
mod theme;
mod ui;
mod usage;
mod voicecmd;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use engine::{Cmd, Phase};
use ui::overlay::{OverlayState, SIZE};

const USAGE: &str = "echoscribe — hold Right Ctrl, speak, it writes

  echoscribe                 open the settings window (starts the app if needed)
  echoscribe daemon          run in the background (overlay + hotkey commands)
  echoscribe start [--model provider/model | --slot alt|indic]
  echoscribe stop            send the current dictation
  echoscribe toggle [...]    start or send
  echoscribe cancel          drop the current dictation
  echoscribe command-start|command-stop   command mode (Right Alt press / release)
  echoscribe action <id>     run an action on the selection
  echoscribe palette         open the actions palette
  echoscribe persona [next|auto|<id>]     switch personality
  echoscribe undo            delete the last dictation
  echoscribe undo-cleanup    swap the last dictation for exactly what was heard
  echoscribe paste-last      type the last dictation again where the cursor is
  echoscribe pause           pause or resume the recording
  echoscribe hinglish        toggle Hinglish (Indic model, Latin script)
  echoscribe code            cycle code mode: editors and terminals → everywhere → off
  echoscribe retry           try the last failed dictation again
  echoscribe note            dictate into the scratchpad (tap to start and stop)
  echoscribe long            long-form recording, saved with a summary
  echoscribe template <id>   speak, and a template shapes it
  echoscribe speak           read the selection aloud
  echoscribe profile <name>  switch profile
  echoscribe incognito       toggle: nothing is kept
  echoscribe transcribe <file>   transcribe an audio or video file (prints it, saves a note)
  echoscribe status [--follow]   idle | recording | transcribing (bar JSON with --follow)
  echoscribe bindings        write ~/.config/hypr/echoscribe.lua and load it last from hyprland.lua
  echoscribe doctor          check microphones, tools, keys, hotkeys and the phone link
  echoscribe quit";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    match cmd {
        "" | "open" | "settings" => {
            if ipc::send("open").is_none() {
                run_app(true);
            }
        }
        "daemon" => run_app(false),
        "snap" => snap(&args),
        "start" | "toggle" => client(&args, true),
        "stop" | "cancel" | "quit" | "reload" | "command-stop" | "undo" | "undo-cleanup" | "paste-last" | "pause" => client(&args, false),
        "command-start" | "action" | "palette" | "persona" | "retry" | "note" | "long" | "template" | "speak" | "profile" | "incognito" | "hinglish" | "code" => client(&args, true),
        "doctor" => doctor::print(),
        "transcribe" => {
            let Some(path) = args.get(1) else {
                eprintln!("echoscribe transcribe <file>");
                std::process::exit(2);
            };
            let cfg = config::Config::load();
            providers::set_local(&cfg.local_bin, &cfg.local_model);
            match engine::transcribe_file(&cfg, std::path::Path::new(path)) {
                Ok(t) => println!("{t}"),
                Err(e) => {
                    eprintln!("echoscribe: {e}");
                    std::process::exit(1);
                }
            }
        }
        "status" => status(args.iter().any(|a| a == "--follow")),
        "bindings" => match hypr::install(&config::Config::load()) {
            Ok(changed) => println!("{} {}", if changed { "wrote" } else { "already current:" }, hypr::path().display()),
            Err(e) => {
                eprintln!("echoscribe: {e}");
                std::process::exit(1);
            }
        },
        _ => {
            println!("{USAGE}");
        }
    }
}

/// The JSON API on the socket, for scripts and other apps:
/// `{"op":"cleanup","text":"…","persona":"formal","app":"gmail"}`,
/// `{"op":"action","id":"shorter","text":"…"}`, `{"op":"transcribe","path":"/x.m4a"}`.
fn api(line: &str) -> String {
    let v: serde_json::Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return serde_json::json!({"ok": false, "error": e.to_string()}).to_string(),
    };
    let cfg = config::Config::load();
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let rule = if s("app").is_empty() { cfg.default_rule.clone() } else { cfg.rule_for(&s("app"), &s("app")) };
    let persona = if s("persona").is_empty() { cfg.persona_for(&rule) } else { cfg.persona(&s("persona")) };
    let res = match s("op").as_str() {
        "cleanup" => providers::cleanup(&cfg, &s("text"), "", &persona, &rule, "", None),
        "action" => match cfg.actions.iter().find(|a| a.id == s("id")) {
            Some(a) => providers::action(&cfg, a, &s("text"), Some(&persona), &rule),
            None => Err("unknown action".into()),
        },
        "transcribe" => engine::transcribe_file(&cfg, std::path::Path::new(&s("path"))),
        "speak" => providers::speak(&s("text"), &cfg.tts_voice).map(|w| {
            audio::play_wav(&w);
            String::new()
        }),
        other => Err(format!("unknown op {other}")),
    };
    match res {
        Ok(t) => serde_json::json!({"ok": true, "text": t}).to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    }
}

/// Headless render for checking the design: `echoscribe snap out.png [scene] [--size WxH]`.
fn snap(args: &[String]) {
    let out = args.get(1).cloned().unwrap_or_else(|| "echoscribe.png".into());
    let mut rune_args = vec!["--snap".to_string(), out];
    if let Some(scene) = args.get(2) {
        rune_args.push("--scene".into());
        rune_args.push(scene.clone());
    }
    // Anything after the scene goes to Rune as is: `--size 1024x680` checks a narrow window.
    rune_args.extend(args.iter().skip(3).cloned());
    rune::App::new(rune::AppSpec::<ui::Ui> { scenes: ui::SCENES, on_key: Some(ui::on_key), setup: Some(|_, w| appicon::set_waker(w)), ..rune::AppSpec::new("EchoScribe", (1280.0, 860.0), ui::Ui::new, ui::view) })
        .compositor(ui::fx::Fx::new(ui::mood))
        .args(rune_args)
        .run();
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn client(args: &[String], launch: bool) {
    let mut line = args[0].clone();
    if matches!(args[0].as_str(), "action" | "persona" | "template" | "profile") {
        line.push(' ');
        line.push_str(args.get(1).map(String::as_str).unwrap_or("next"));
    }
    if let Some(m) = flag(args, "--model") {
        line.push_str(&format!(" model={m}"));
    }
    if let Some(s) = flag(args, "--slot") {
        line.push_str(&format!(" slot={s}"));
    }
    if ipc::send(&line).is_some() {
        return;
    }
    if !launch {
        return;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| "echoscribe".into());
    let _ = std::process::Command::new(exe).arg("daemon").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(100));
        if ipc::send(&line).is_some() {
            return;
        }
    }
    eprintln!("echoscribe: the app did not start");
    std::process::exit(1);
}

fn status(follow: bool) {
    let path = config::runtime_dir().join("state");
    let read = || std::fs::read_to_string(&path).map(|s| s.trim().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "idle".into());
    if !follow {
        println!("{}", read());
        return;
    }
    let cfg_path = config::config_path();
    let mut cfg = config::Config::load();
    let mut cfg_mtime = std::fs::metadata(&cfg_path).and_then(|m| m.modified()).ok();
    let mut last = String::new();
    loop {
        let mtime = std::fs::metadata(&cfg_path).and_then(|m| m.modified()).ok();
        if mtime != cfg_mtime {
            cfg = config::Config::load();
            cfg_mtime = mtime;
        }
        let s = if ipc::running() { read() } else { "off".to_string() };
        let voice = if cfg.persona_mode == "auto" { "voice by app".to_string() } else { cfg.persona(&cfg.persona_mode).name };
        let class = if cfg.incognito && s == "idle" { "incognito".to_string() } else { s.clone() };
        let line = serde_json::json!({"text": "", "alt": class, "class": class, "tooltip": format!("EchoScribe: {s} · {voice}{}{}", if cfg.incognito { " · incognito" } else { "" }, if cfg.profile.is_empty() { String::new() } else { format!(" · {}", cfg.profile) })}).to_string();
        if line != last {
            println!("{line}");
            last = line;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn tray_icon() -> rune::TrayIcon {
    // The mark: the waveform mic with its ember, white on transparent.
    rune::TrayIcon::rgba(32, 32, ui::brand::tray_pixels(32))
}

fn tray_menu(cfg: &config::Config) -> Vec<rune::TrayItem> {
    use rune::TrayItem;
    vec![
        TrayItem::action("open", "Open EchoScribe"),
        TrayItem::action("palette", "Actions palette…"),
        TrayItem::Separator,
        TrayItem::action("toggle", if cfg.enabled { "Turn dictation off" } else { "Turn dictation on" }),
        TrayItem::action("persona", "Next personality"),
        TrayItem::action("incognito", if cfg.incognito { "Leave incognito" } else { "Go incognito" }),
        TrayItem::action("note", "Dictate a note"),
        TrayItem::action("paste-last", "Paste last dictation"),
        TrayItem::Separator,
        TrayItem::action("hinglish", if cfg.hinglish { "Hinglish: on" } else { "Hinglish: off" }),
        TrayItem::action(
            "code",
            match cfg.code_mode.as_str() {
                "on" => "Code mode: everywhere",
                "off" => "Code mode: off",
                _ => "Code mode: editors and terminals",
            },
        ),
        TrayItem::action("mic", if cfg.mic == "phone" { "Microphone: phone" } else { "Microphone: this laptop" }),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit"),
    ]
}

/// On every start under Hyprland: make sure our shortcuts are written, loaded last and
/// pointing at this binary, so installing the app is enough for its keys to win. A build run
/// from a cargo target directory leaves the installed app's shortcuts alone.
fn claim_hotkeys(cfg: &config::Config) {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() || hypr::exe().contains("/target/") {
        return;
    }
    hypr::recover();
    match hypr::install(cfg) {
        Ok(true) => applog::info("Shortcuts written and Hyprland reloaded"),
        Ok(false) => {}
        Err(e) => applog::info(format!("Couldn't write shortcuts: {e}")),
    }
}

fn run_app(open: bool) {
    let mut cfg = config::Config::load();
    applog::info("EchoScribe started");
    claim_hotkeys(&cfg);
    theme::apply(cfg.follow_theme);
    if sync::pull(&mut cfg) > 0 {
        let _ = cfg.save();
    }
    let mut app = rune::App::new(rune::AppSpec::<ui::Ui> { min_size: Some((960.0, 680.0)), on_key: Some(ui::on_key), setup: Some(|_, w| appicon::set_waker(w)), ..rune::AppSpec::new("EchoScribe", (1280.0, 860.0), ui::Ui::new, ui::view) })
        .compositor(ui::fx::Fx::new(ui::mood))
        .modifier_keys()
        .keep_running();
    if !open {
        app = app.windowless();
    }
    let overlay = app.overlay(
        rune::ConfiguredOverlay::from(rune::OverlaySpec {
            name: "echoscribe-overlay",
            size: SIZE,
            edge: if cfg.overlay.position == "Top" { rune::ScreenEdge::Top } else { rune::ScreenEdge::Bottom },
            margin: 0.0,
            align: rune::Align::Center,
            inset: 0.0,
            interactive: false,
            view: ui::overlay::view,
        })
        .compositor(ui::fx::Fx::new(ui::overlay::mood)),
        OverlayState { prefs: cfg.overlay.clone(), keys: ui::overlay::keys_of(&cfg), ..OverlayState::default() },
    );
    if cfg.overlay.resting_dot {
        overlay.show();
    }
    let (palette, palette_window) = app.window(
        rune::WindowSpec::new("palette", rune::AppSpec::new("EchoScribe Actions", (560.0, 460.0), ui::palette::Palette::new, ui::palette::view))
            .options(rune::WindowOptions { visible: false, resizable: false, ..Default::default() }),
    );
    let (landing, landing_window) = app.window(
        rune::WindowSpec::new("landing", rune::AppSpec::new("EchoScribe Landing", (520.0, 320.0), ui::landing::Landing::new, ui::landing::view))
            .options(rune::WindowOptions { visible: false, resizable: false, ..Default::default() }),
    );
    let handle = app.handle();

    let generation = Arc::new(AtomicU64::new(0));
    let (ov, h) = (overlay.clone(), handle.clone());
    let phase_hook = move |p: &Phase| {
        let gen_now = generation.fetch_add(1, Ordering::SeqCst) + 1;
        let p2 = p.clone();
        let idle = matches!(p, Phase::Idle);
        if !idle {
            ov.show();
        }
        ov.update(move |st, _| {
            if matches!(p2, Phase::Listening { near_cap: false, .. }) && !matches!(st.phase, Phase::Listening { .. }) {
                st.levels.iter_mut().for_each(|l| *l = 0.0);
                st.secs = 0.0;
                st.live.clear();
            }
            if matches!(p2, Phase::Done { .. }) {
                st.landed_at = Some(std::time::Instant::now());
            }
            st.phase = p2;
        });
        if idle {
            let (ov2, g) = (ov.clone(), generation.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(480));
                if g.load(Ordering::SeqCst) == gen_now {
                    ov2.update(|st, _| {
                        if !st.prefs.resting_dot {
                            st.shown = false;
                        }
                    });
                    let resting = config::Config::load().overlay.resting_dot;
                    if !resting {
                        ov2.hide();
                    }
                }
            });
        }
        phone::on_phase(p);
        let p3 = p.clone();
        h.update(move |s, _| {
            if matches!(p3, Phase::Done { .. }) {
                s.landed_at = Some(std::time::Instant::now());
                let words = |h: &[history::Entry]| h.iter().map(|e| e.text.split_whitespace().count()).sum::<usize>();
                let before = words(&s.history);
                s.history = history::load(s.cfg.history_days);
                s.hist_sel = 0;
                // A little celebration at word milestones.
                let after = words(&s.history);
                if let Some(m) = [1_000, 5_000, 10_000, 25_000, 50_000, 100_000, 250_000, 500_000, 1_000_000].into_iter().find(|m| before < *m && after >= *m) {
                    // At 40 words a minute of typing.
                    let mins = m / 40;
                    let spared = if mins < 120 { format!("{mins} minutes") } else { format!("{} hours", mins / 60) };
                    s.say(format!("✦ {} words dictated. That's {spared} you didn't type.", m.to_string().as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(",")), true);
                }
            }
            if matches!(p3, Phase::Listening { near_cap: false, .. }) {
                s.levels.iter_mut().for_each(|l| *l = 0.0);
                s.live_text.clear();
            }
            if matches!(p3, Phase::Notice(_) | Phase::Done { .. }) {
                s.reload();
            }
            match &p3 {
                Phase::Error(e) => s.can_retry = !e.contains("password") && !e.contains("Select some text"),
                Phase::Done { .. } => s.can_retry = false,
                _ => {}
            }
            s.phase = p3;
        });
    };
    let (ov, h) = (overlay.clone(), handle.clone());
    let level_hook = move |l: f32, secs: f32| {
        ov.update(move |st, _| st.push_level(l, secs));
        h.update(move |s, _| {
            s.levels.remove(0);
            s.levels.push(l);
        });
    };
    let (ov, h) = (overlay.clone(), handle.clone());
    let live_hook = move |t: String| {
        phone::on_live(&t);
        let t2 = t.clone();
        ov.update(move |st, _| st.live = t2);
        h.update(move |s, _| s.live_text = t);
    };
    let (lh, lw) = (landing.clone(), landing_window.clone());
    let landing_hook = move |t: String| {
        lh.update(move |s, _| s.hold(t));
        lw.open();
    };
    let engine = engine::spawn(engine::Hooks { phase: Box::new(phase_hook), level: Box::new(level_hook), live: Box::new(live_hook), landing: Box::new(landing_hook) });
    phone::init(engine.clone());
    let e3 = engine.clone();
    palette.update(move |p, _| p.engine = Some(e3));
    let e4 = engine.clone();
    landing.update(move |l, _| l.engine = Some(e4));

    // Tray icon: status, quick switches, open.
    let (te, th, tp, tpw) = (std::sync::Mutex::new(engine.clone()), handle.clone(), palette.clone(), palette_window.clone());
    let tray = rune::Tray::new(rune::TraySpec::new("echoscribe", "EchoScribe", tray_icon()).tooltip("EchoScribe").menu(tray_menu(&cfg)), move |ev| {
        let send = |c: Cmd| drop(te.lock().unwrap().send(c));
        match ev {
            rune::TrayEvent::Activate { token } => match token {
                Some(t) => th.activate(&t),
                None => th.open(),
            },
            rune::TrayEvent::Menu(id) => match id.as_str() {
                "open" => th.open(),
                "palette" => {
                    tp.update(|p, _| p.reset());
                    tpw.open();
                }
                "toggle" => {
                    let mut c = config::Config::load();
                    c.enabled ^= true;
                    let _ = c.save();
                    send(Cmd::Reload);
                    th.update(|s, _| s.reload());
                }
                "persona" => send(Cmd::Persona("next".into())),
                "incognito" => send(Cmd::Incognito),
                "note" => send(Cmd::Note),
                "paste-last" => send(Cmd::PasteLast),
                "hinglish" => send(Cmd::Hinglish),
                "code" => send(Cmd::Code),
                "mic" => {
                    let mut c = config::Config::load();
                    c.mic = if c.mic == "phone" { String::new() } else { "phone".into() };
                    let _ = c.save();
                    send(Cmd::Reload);
                    th.update(|s, _| s.reload());
                }
                "quit" => th.quit(),
                _ => {}
            },
            _ => {}
        }
    })
    .ok();
    let tray = std::sync::Arc::new(std::sync::Mutex::new(tray));

    // Every minute: merge what other devices shared, refresh the tray. Every hour: check keys.
    let (se, sh, st) = (std::sync::Mutex::new(engine.clone()), handle.clone(), tray.clone());
    std::thread::Builder::new()
        .name("echoscribe-chores".into())
        .spawn(move || {
            let mut minutes = 0u64;
            // Over 80% when last looked: warn on the way past it, once, not every minute in it.
            let budget = config::Config::load().budget;
            let mut over = budget > 0.0 && usage::used_fraction(budget).is_some_and(|f| f >= 0.8);
            loop {
                std::thread::sleep(Duration::from_secs(60));
                minutes += 1;
                let mut c = config::Config::load();
                if sync::pull(&mut c) > 0 {
                    let _ = c.save();
                    let _ = se.lock().unwrap().send(Cmd::Reload);
                    sh.update(|s, _| s.reload());
                }
                if let Some(t) = st.lock().unwrap().as_ref() {
                    t.set_menu(tray_menu(&c));
                    let used = usage::used_fraction(c.budget).map(|f| format!(" · {:.0}% of budget", f * 100.0)).unwrap_or_default();
                    t.set_tooltip(format!("EchoScribe{}{used}", if c.incognito { " · incognito" } else { "" }));
                }
                let now_over = c.budget > 0.0 && usage::used_fraction(c.budget).is_some_and(|f| f >= 0.8);
                if now_over && !over {
                    output::notify("EchoScribe budget", "80% of this month's budget is used.");
                }
                over = now_over;
                if c.health_checks && minutes.is_multiple_of(60) {
                    sh.update(|s, _| {
                        for p in secrets::PROVIDERS {
                            if secrets::has(p) {
                                s.verify_key(p);
                            }
                        }
                    });
                }
            }
        })
        .ok();

    let (h, e2, ov2) = (handle.clone(), engine.clone(), overlay.clone());
    handle.update(move |s, _| {
        s.engine = Some(e2);
        s.handle = Some(h);
        s.overlay = Some(ov2);
        for p in secrets::PROVIDERS {
            if secrets::has(p) {
                s.verify_key(p);
            }
        }
        s.suggestions = learn::suggestions(&s.cfg);
    });

    let h = handle.clone();
    let tx = std::sync::Mutex::new(engine);
    let served = ipc::serve(move |line| {
        let mut words = line.split_whitespace();
        let verb = words.next().unwrap_or("");
        let arg = line.split_whitespace().nth(1).filter(|a| !a.contains('=')).unwrap_or("").to_string();
        let mut model = None;
        let mut slot = None;
        for w in words {
            if let Some(m) = w.strip_prefix("model=") {
                model = Some(m.to_string());
            }
            if let Some(s) = w.strip_prefix("slot=") {
                slot = Some(s.to_string());
            }
        }
        let send = |c: Cmd| {
            let _ = tx.lock().unwrap().send(c);
        };
        match verb {
            "ping" => "pong".into(),
            "start" => {
                send(Cmd::Start { model, slot });
                "ok".into()
            }
            "toggle" => {
                send(Cmd::Toggle { model, slot });
                "ok".into()
            }
            "stop" => {
                send(Cmd::Stop);
                "ok".into()
            }
            "cancel" => {
                send(Cmd::Cancel);
                "ok".into()
            }
            "command-start" => {
                send(Cmd::Command(true));
                "ok".into()
            }
            "command-stop" => {
                send(Cmd::Command(false));
                "ok".into()
            }
            "action" => {
                send(Cmd::Action(arg.clone()));
                "ok".into()
            }
            "persona" => {
                send(Cmd::Persona(if arg.is_empty() { "next".into() } else { arg.clone() }));
                "ok".into()
            }
            "undo" => {
                send(Cmd::Undo);
                "ok".into()
            }
            "undo-cleanup" => {
                send(Cmd::UndoCleanup);
                "ok".into()
            }
            "paste-last" => {
                send(Cmd::PasteLast);
                "ok".into()
            }
            "pause" => {
                send(Cmd::Pause);
                "ok".into()
            }
            "hinglish" => {
                send(Cmd::Hinglish);
                h.update(|s, _| s.reload());
                "ok".into()
            }
            "code" => {
                send(Cmd::Code);
                h.update(|s, _| s.reload());
                "ok".into()
            }
            "phone-status" => match phone::online() {
                Some(p) => format!("bridged {}", p.name),
                None if phone::bridged() => "bridged".into(),
                None => "none".into(),
            },
            "retry" => {
                send(Cmd::Retry);
                "ok".into()
            }
            "note" => {
                send(Cmd::Note);
                "ok".into()
            }
            "long" => {
                send(Cmd::Long);
                "ok".into()
            }
            "template" => {
                send(Cmd::Template(arg.clone()));
                "ok".into()
            }
            "speak" => {
                send(Cmd::Speak);
                "ok".into()
            }
            "profile" => {
                send(Cmd::Profile(arg.clone()));
                h.update(|s, _| s.reload());
                "ok".into()
            }
            "incognito" => {
                send(Cmd::Incognito);
                "ok".into()
            }
            "transcribe" => {
                send(Cmd::TranscribeFile(std::path::PathBuf::from(line.split_once(' ').map(|x| x.1).unwrap_or("").trim())));
                "ok".into()
            }
            _ if line.trim_start().starts_with('{') => api(line),
            "palette" => {
                palette.update(|p, _| p.reset());
                palette_window.open();
                "ok".into()
            }
            "reload" => {
                send(Cmd::Reload);
                h.update(|s, _| s.cfg = config::Config::load());
                "ok".into()
            }
            "open" => {
                h.open();
                "ok".into()
            }
            "quit" => {
                h.quit();
                "ok".into()
            }
            other => format!("unknown command {other}"),
        }
    }, |stream| {
        if config::Config::load().phone_bridge {
            phone::adopt(stream);
        }
    });
    if let Err(e) = served {
        eprintln!("echoscribe: {e}");
        if ipc::running() {
            if open {
                let _ = ipc::send("open");
            }
            return;
        }
    }
    app.run();
}
