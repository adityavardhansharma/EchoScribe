//! The eight pages and the first-run sheet.

use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text, text_input};

use super::kit::*;
use super::{KeyState, Page, Ui};
use crate::config::Word;
use crate::engine::{Cmd, Phase};
use crate::{history, hypr, providers, secrets};

/// The EchoScribe mark (see `brand`).
pub fn glyph(size: f32, color: Color) -> El {
    super::brand::mark(size, color, false)
}

pub fn title(kicker: &str, headline: &str, sub: &str) -> El {
    // The kicker ("02 · Providers") isn't drawn any more: the rail already says where you are.
    let _ = kicker;
    // Every headline ends on an ember full stop: the sentence has landed.
    let (body_text, stop) = match headline.strip_suffix('.') {
        Some(h) => (h, true),
        None => (headline, false),
    };
    col()
        .gap(10.0)
        .child(row().items_end().child(text(body_text).font(display(40.0)).color(ink())).child(if stop { text(".").font(display(40.0)).color(ember()) } else { el() }))
        .child(text(sub).font(TextStyle::new(14.5, 400.0).lh(22.0)).color(ink2()).max_w(600.0).wrap())
}

fn panel(s: &Ui, key: &str) -> El {
    let warmth = if s.listening() && s.page == Page::Home { 1.0 } else { 0.0 };
    glass(key, warmth)
}

fn transcribers() -> Vec<(&'static str, &'static str, &'static str, &'static str, &'static str)> {
    vec![
        ("deepgram/nova-3", "Multilingual, code-switching", "English + Hindi mixed", "~210 ms", "$0.0043/min"),
        ("deepgram/nova-3-medical", "Clinical vocabulary", "Domain terms", "~230 ms", "$0.0043/min"),
        ("sarvam/saaras:v4", "22 Indic languages, auto-detect", "Indic, Hinglish", "~390 ms", "₹30/hr"),
        ("fish/transcribe-2-pro", "Auto-detects, takes your words as keyterms", "39 languages", "$0.16/hr", "$0.16/hr"),
        ("groq/whisper-large-v3-turbo", "Whisper on fast hardware", "Speed, 99 languages", "~150 ms", "$0.04/hr"),
        ("groq/whisper-large-v3", "Full Whisper", "Accuracy", "~300 ms", "$0.11/hr"),
    ]
}

const OPENROUTER_SEED: [&str; 3] = ["google/gemini-2.5-flash", "mistralai/voxtral-small-24b-2507", "openai/gpt-4o-audio-preview"];

pub const CLEANERS: [(&str, &str, &str); 7] = [
    ("sarvam/sarvam-105b-conversations", "Indic-aware, natural Hinglish", "~380 ms"),
    ("sarvam/sarvam-m", "Smaller, faster", "~220 ms"),
    ("groq/llama-3.1-8b-instant", "Ultra-fast light cleanup", "~90 ms"),
    ("groq/llama-3.3-70b-versatile", "Fast, strong English", "~180 ms"),
    ("openrouter/anthropic/claude-haiku-4.5", "Careful with meaning and code", "~600 ms"),
    ("openrouter/google/gemini-2.5-flash", "Cheap, multilingual", "~500 ms"),
    ("off", "Type the raw transcript", "0 ms"),
];

fn short(model: &str) -> &str {
    if model == "off" { "off" } else { providers::model_of(model) }
}

// ---------------------------------------------------------------- Home

pub fn home(s: &Ui, cx: &Cx<Ui>) -> El {
    let talk = hypr::pretty(&s.cfg, "dictate");
    let edit = hypr::pretty(&s.cfg, "command");
    let (headline, sub) = match &s.phase {
        Phase::Listening { mode: crate::engine::Mode::Command(n), .. } => ("Say what to change".to_string(), format!("Editing {n} selected word{} · release {edit} when done", if *n == 1 { "" } else { "s" })),
        Phase::Listening { mode: crate::engine::Mode::Write, .. } => ("Say what to write".to_string(), format!("Nothing selected, so this writes new text · release {edit}")),
        Phase::Listening { locked: true, app, persona, .. } => ("Hands-free".to_string(), format!("Into {app} as {persona} · tap {talk} to send")),
        Phase::Listening { app, persona, .. } => ("I'm listening".to_string(), format!("Into {app} as {persona} · release {talk} to send")),
        Phase::Transcribing { model } => ("Transcribing".to_string(), format!("{} is listening back", short(model))),
        Phase::Cleaning { engine, persona } => ("Cleaning up".to_string(), format!("{} is polishing it as {persona}", short(engine))),
        Phase::Working { title, detail } => (title.clone(), detail.clone()),
        Phase::Notice(n) => (n.clone(), format!("Hold {talk} and speak.")),
        Phase::Done { latency_ms, copied, .. } => (if *copied { "Copied to clipboard".into() } else { "Typed".into() }, format!("{:.2} s round trip", *latency_ms as f32 / 1000.0)),
        Phase::Error(e) => ("That didn't work".to_string(), e.clone()),
        Phase::Idle if !s.cfg.enabled => ("Dictation is off".to_string(), "Turn it on in Settings.".to_string()),
        Phase::Idle if talk == "no key" => ("Press the disc and speak".to_string(), "Dictation has no shortcut; give it one on the Hotkeys page.".to_string()),
        Phase::Idle => (format!("Hold {talk} and speak"), "Or press the disc. Your words land wherever the cursor is.".to_string()),
    };
    let hero = super::brand::hero(s, headline, sub);

    // Today, said the way you'd say it: a sentence, with the numbers as the loud words.
    // History is newest first, so today's entries are a prefix.
    let today: Vec<&history::Entry> = s.history.iter().take_while(|e| history::days_ago(e.at) <= 0).collect();
    let words: usize = today.iter().map(|e| e.text.split_whitespace().count()).sum();
    let avg = if s.history.is_empty() { 0.0 } else { s.history.iter().take(20).map(|e| e.latency_ms as f32).sum::<f32>() / s.history.len().min(20) as f32 / 1000.0 };
    let saved = (words as f32 / 40.0 - today.iter().map(|e| e.seconds).sum::<f32>() / 60.0).max(0.0);
    let mut say = row().key("say").flex_wrap().gaps(2.0, 7.0).items_end();
    let mut put = |t: &str, loud: bool| {
        for w in t.split_whitespace() {
            say = std::mem::replace(&mut say, row()).child(text(w.to_string()).font(TextStyle::new(24.0, if loud { 600.0 } else { 400.0 }).tracking(-0.5).lh(36.0).features("'tnum' 1")).color(if loud { ink() } else { ink3() }));
        }
    };
    if s.history.is_empty() {
        put("Nothing said yet. Your first sentence starts the tape.", false);
    } else if today.is_empty() {
        put("Nothing said yet today. Your words usually land in", false);
        put(&format!("{avg:.2} seconds."), true);
    } else {
        put("Today you said", false);
        put(&count(words, "word", "words"), true);
        put("in", false);
        put(&format!("{}.", count(today.len(), "dictation", "dictations")), true);
        put(if today.len() == 1 { "It landed in" } else { "They landed in" }, false);
        put(&format!("{avg:.2} seconds"), true);
        if saved >= 1.0 {
            put("and saved you", false);
            put(&count(saved.round() as usize, "minute", "minutes"), true);
            put("of typing.", false);
        }
    }
    // The day as a reel of tape: one length per dictation, as long as it had words.
    let inks = [ember(), amber(), volt(), violet(), ok()];
    let mut tape = row().key("tape").w_full().h(14.0).gap(3.0).items_center();
    if today.is_empty() {
        tape = tape.child(el().grow(1.0).h(2.0).radius(1.0).fill(white(0.07)));
    }
    for e in today.iter().rev().take(60) {
        let n = e.text.split_whitespace().count().max(1) as f32;
        let hue = inks[e.app.bytes().map(|b| b as usize).sum::<usize>() % inks.len()];
        tape = tape.child(el().grow(n).min_w(3.0).h(10.0).radius(3.0).fill(hue).linear_gradient(0.0, [(0.0, hue.alpha(0.55)), (1.0, hue)]).transition(rune::Transition::scale(0.6)));
    }
    let day = col().gap(14.0).child(label("Today")).child(say).child(tape).child(
        row().justify_between().child(text("first word").font(mono(10.5)).color(faint())).child(text(if today.is_empty() { "the tape starts when you speak" } else { "each length is one dictation" }).font(mono(10.5)).color(faint())).child(text("now").font(mono(10.5)).color(faint())),
    );

    // The signal chain: your voice goes in on the left and comes out as text on the right.
    // Each stop is a ball of chrome you can press; while a sentence is in flight a bolt runs
    // down the wire and the stop that's working turns gold.
    let live: Option<usize> = match &s.phase {
        Phase::Listening { .. } => Some(0),
        Phase::Transcribing { .. } => Some(1),
        Phase::Cleaning { .. } | Phase::Working { .. } => Some(2),
        Phase::Done { .. } => Some(4),
        _ => None,
    };
    let after = if s.cfg.cleanup.runs_after(&s.cfg.model) { "after every model" } else { "off for this model" };
    let mic = s.mics.iter().find(|m| if s.cfg.mic.is_empty() || s.cfg.mic == "phone" { m.default } else { m.name == s.cfg.mic }).map(|m| m.label.clone()).unwrap_or_else(|| "default input".into());
    let stops: [(&'static str, &str, String, String, Page); 5] = [
        ("stop-mic", "You", if s.cfg.mic == "phone" { "Phone mic".into() } else { "This mic".into() }, mic, Page::Settings),
        ("stop-asr", "Hears", short(&s.cfg.model).to_string(), providers::label(providers::provider_of(&s.cfg.model)).to_string(), Page::Models),
        ("stop-clean", "Cleans", short(&s.cfg.cleanup.engine).to_string(), after.to_string(), Page::Cleanup),
        ("stop-words", "Spells", format!("{} words", s.cfg.words.len()), format!("close matches at {}%", s.cfg.fuzzy), Page::Cleanup),
        ("stop-voice", "Writes as", if s.cfg.persona_mode == "auto" { "By app".to_string() } else { s.cfg.persona(&s.cfg.persona_mode).name }, format!("{} app rules", s.cfg.rules.len()), Page::Style),
    ];
    let cw = cx.layout_size("chain").map(|r| r[0]).unwrap_or(980.0);
    let inset = cw / 10.0;
    let flying = matches!(live, Some(1) | Some(2));
    // Each stop's labels may use its whole fifth of the wire, less a little air.
    let stop_w = (cw / 5.0 - 12.0).max(120.0);
    let mut chain = row().key("chain").w_full().items_start();
    chain = chain.child(el().pin(Some(inset), Some(21.0), Some(inset), None).h(2.0).radius(1.0).fill(white(0.08)).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, ember().alpha(0.5)), (0.5, white(0.1)), (1.0, ok().alpha(0.5))]).inert());
    if flying {
        chain = chain.child(rune::effect(super::fx::WIRE).effect_data([super::fx::VOLT, 0.5, 0.0, 0.0]).effect_bleed(30.0).pin(Some(inset), Some(10.0), Some(inset), None).h(24.0).inert());
    }
    for (i, (key, verb, v, d, page)) in stops.into_iter().enumerate() {
        let hot = live == Some(i);
        let ball = el()
            .size(44.0, 44.0)
            .radius(22.0)
            .fill(c("#2A2B30"))
            .box_shadow(rune::Shadow { x: 0.0, y: 8.0, blur: 18.0, spread: 0.0, color: black(0.6), inset: false })
            .box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: if hot { 30.0 } else { 0.0 }, spread: 0.0, color: amber().alpha(if hot { 0.6 } else { 0.0 }), inset: false })
            .motion(MORPH)
            .child(fx_layer(super::fx::METAL, [if hot { 1.0 } else { 0.0 }, 0.0, if hot { 1.0 } else { 0.0 }, 0.0]).radius(22.0))
            .child(row().pin(Some(8.0), Some(8.0), Some(8.0), Some(8.0)).center().radius(14.0).fill(c("#0C0C0F")).box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 3.0, spread: 0.0, color: black(0.8), inset: true }).child(text(format!("{}", i + 1)).font(TextStyle::new(12.0, 600.0).mono()).color(if hot { amber() } else { ink2() })));
        chain = chain.child(
            col()
                .key(key)
                .role("button")
                .label(verb)
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(4.0)
                .press_scale(0.95)
                .on_press(move |s: &mut Ui| super::go(s, page))
                .child(ball)
                .child(label(verb).mt(10.0))
                .child(text(v).font(TextStyle::new(14.0, 600.0).tracking(-0.2)).color(ink()).max_lines(1).max_w(stop_w))
                .child(text(d).font(small()).color(ink3()).max_lines(1).max_w(stop_w)),
        );
    }
    let path = col().gap(18.0).child(label("How a sentence gets written")).child(chain);

    // The last thing it wrote, as writing: a line of text with the cursor still on it.
    let last = match &s.phase {
        Phase::Done { text: t, .. } => Some(("just now".to_string(), t.clone())),
        _ => s.history.first().map(|e| (history::when(e.at).1, e.text.clone())),
    };
    let (when, t) = last.unwrap_or(("never".to_string(), format!("Hold {talk} and say a sentence. It shows up here, and wherever your cursor is.")));
    let caret = el().w(2.0).h(22.0).radius(1.0).fill(ember()).shadow(0.0, 10.0, ember().alpha(0.8)).looping(rune::LoopSpec::opacity(1.1, 0.0, 0.15, 1.0));
    let written = col()
        .key("last")
        .grow(1.6)
        .min_w(340.0)
        .gap(12.0)
        .role("button")
        .label("Open history")
        .on_press(|s: &mut Ui| super::go(s, Page::History))
        .child(label(&format!("Last written · {when}")))
        .child(row().gap(14.0).items_start().child(caret.mt(4.0)).child(text(format!("“{t}”")).font(TextStyle::new(19.0, 400.0).lh(30.0).tracking(-0.2)).color(c("#E4E3E0")).wrap().max_lines(4).grow(1.0).min_w(0.0)));

    // Who's plugged in: a rack of lights.
    let mut rack = col().key("prov").grow(1.0).min_w(240.0).gap(10.0).role("button").label("Providers").on_press(|s: &mut Ui| super::go(s, Page::Providers)).child(label("Plugged in"));
    for p in secrets::PROVIDERS {
        let (dot, note) = match &s.keys[p].state {
            KeyState::Missing => (None, "no key".to_string()),
            KeyState::Saved => (Some(ok()), "ready".to_string()),
            KeyState::Checking => (Some(volt()), "checking".to_string()),
            KeyState::Good(n) => (Some(ok()), n.clone()),
            KeyState::Bad(_) => (Some(bad()), "rejected".to_string()),
        };
        rack = rack.child(row().h(20.0).gap(10.0).items_center().child(led(dot)).child(text(providers::label(p)).font(TextStyle::new(13.0, 500.0)).color(if dot.is_some() { ink() } else { faint() })).child(el().grow(1.0).h(1.0).fill(white(0.05))).child(text(note).font(mono(10.5)).color(ink3()).max_lines(1).max_w(120.0)));
    }

    col()
        .key("home")
        .w_full()
        .child(hero)
        .child(super::extra::devices_strip(s))
        .child(day.px(8.0).mt(36.0))
        .child(path.px(8.0).mt(44.0))
        .child(row().gap(48.0).flex_wrap().items_start().px(8.0).mt(48.0).child(written).child(rack))
}

// ---------------------------------------------------------------- Providers

fn provider_card(s: &Ui, _cx: &Cx<Ui>, p: &'static str) -> El {
    let f = &s.keys[p];
    let caps = match p {
        "deepgram" => "nova-3 · keyterms · smart format",
        "sarvam" => "saaras:v4 · sarvam-105b · Hinglish",
        "fish" => "transcribe-2-pro · keyterms",
        "openrouter" => "audio models · any chat model",
        _ => "whisper-large-v3-turbo · llama",
    };
    let role = match p {
        "deepgram" | "fish" => "Transcribe",
        "openrouter" => "Audio models · clean up",
        _ => "Transcribe · clean up",
    };
    let (dot, state) = match &f.state {
        KeyState::Missing => (None, "No key".to_string()),
        KeyState::Saved => (Some(ok()), "Saved".to_string()),
        KeyState::Checking => (Some(c("#BFD3FF")), "Checking".to_string()),
        KeyState::Good(n) => (Some(ok()), n.clone()),
        KeyState::Bad(e) => (Some(bad()), e.clone()),
    };
    let present = f.masked.is_some();
    let mono_letters = match p {
        "deepgram" => "Dg",
        "sarvam" => "Sv",
        "fish" => "Fa",
        "openrouter" => "Or",
        _ => "Gq",
    };
    let key = format!("card-{p}");
    let mut card = if present {
        panel(s, &key)
    } else {
        sunk().key(key.clone()).radius(22.0)
    };
    card = card.grow(1.0).min_w(340.0).padding(22.0).gap(14.0);
    if present {
        // Plugged in: a hairline of charge crawls its edge (red if the key was rejected).
        let hue = if matches!(f.state, KeyState::Bad(_)) { super::fx::RED } else if matches!(f.state, KeyState::Checking) { super::fx::VOLT } else { super::fx::EMBER };
        card = card.child(fx_layer(super::fx::BOLT, [if matches!(f.state, KeyState::Checking) { 1.0 } else { 0.0 }, hue, 0.5, 0.0]).effect_bleed(20.0).radius(22.0));
    }
    if matches!(f.state, KeyState::Checking) {
        card = card.border(1.0, c("#BFD3FF").alpha(0.7)).shadow(0.0, 24.0, c("#9EC0FF").alpha(0.35));
    }
    let field: El = if f.editing || !present {
        row()
            .gap(8.0)
            .child(
                well()
                    .grow(1.0)
                    .h(40.0)
                    .px(12.0)
                    .center_y()
                    .child(
                        text_input(&f.edit, mono(12.5))
                            .key(format!("key-{p}"))
                            .w_full()
                            .single_line()
                            .secure()
                            .color(ink())
                            .placeholder("Paste API key", faint())
                            .on_edit(move |s: &mut Ui| &mut s.keys.get_mut(p).unwrap().edit)
                            .on_submit(move |s: &mut Ui, tx| save_key(s, p, tx)),
                    ),
            )
            .child(if present {
                button(&format!("cancel-{p}"), "Cancel", move |s: &mut Ui, _| {
                    let k = s.keys.get_mut(p).unwrap();
                    k.edit.clear();
                    k.editing = false;
                })
            } else {
                el()
            })
            .child(button_primary(&format!("save-{p}"), "Save", move |s: &mut Ui, tx| save_key(s, p, tx)))
    } else {
        row()
            .gap(8.0)
            .items_center()
            .child(well().grow(1.0).h(40.0).px(12.0).center_y().child(text(f.masked.clone().unwrap_or_default()).font(mono(12.0)).color(ink2())))
            .child(button(&format!("replace-{p}"), "Replace", move |s: &mut Ui, _| {
                let k = s.keys.get_mut(p).unwrap();
                k.editing = true;
                k.edit.focused = true;
            }))
    };
    let mut actions = row().gap(8.0);
    if present {
        actions = actions
            .child(button(&format!("test-{p}"), "Test", move |s: &mut Ui, _| s.verify_key(p)))
            .child(danger(&format!("remove-{p}"), "Remove", move |s: &mut Ui, _| {
                // Keys are long and often can't be shown again by the provider, so a misclick
                // here must be recoverable: hold the old one until the toast is gone.
                let old = secrets::get(p);
                secrets::clear(p);
                let k = s.keys.get_mut(p).unwrap();
                k.masked = None;
                k.state = KeyState::Missing;
                s.send(Cmd::Reload);
                let Some(old) = old else { return };
                s.toast_undo(format!("{} key removed from the keyring", providers::label(p)), move |s| {
                    if secrets::set(p, &old).is_ok() {
                        let k = s.keys.get_mut(p).unwrap();
                        k.masked = Some(secrets::mask(&old));
                        k.state = KeyState::Saved;
                        s.send(Cmd::Reload);
                        s.verify_key(p);
                    }
                });
            }));
    }
    card.child(row().justify_between().items_center().child(label(role)).child(row().gap(7.0).items_center().child(led(dot)).child(text(state).font(small()).color(ink2()).max_w(150.0).max_lines(1))))
        .child(row().size(52.0, 52.0).center().radius(16.0).fill(c("#1A1A1F")).border(1.0, white(0.08)).child(if present { fx_layer(super::fx::METAL, [0.0, 4.0, 0.0, 0.0]).radius(16.0) } else { el() }).child(text(mono_letters).font(display(18.0)).color(if present { ink() } else { faint() })))
        .child(col().gap(4.0).child(text(providers::label(p)).font(TextStyle::new(20.0, 400.0).tracking(-0.4)).color(if present { ink() } else { ink2() })).child(text(caps).font(mono(11.5)).color(ink3())))
        .child(field)
        .child(actions)
}

fn save_key(s: &mut Ui, p: &'static str, tx: &mut Tx) {
    let v = s.keys[p].edit.text.clone();
    match secrets::set(p, &v) {
        Ok(()) => {
            let k = s.keys.get_mut(p).unwrap();
            k.edit.clear();
            k.masked = Some(secrets::mask(v.trim()));
            k.editing = false;
            k.state = KeyState::Saved;
            s.toast(format!("{} key saved to the keyring", providers::label(p)), true, tx);
            s.verify_key(p);
            if p == "openrouter" {
                s.load_or_models();
            }
            s.send(Cmd::Reload);
        }
        Err(e) => s.toast(e, false, tx),
    }
}

pub fn providers(s: &Ui, cx: &Cx<Ui>) -> El {
    let mut cards = row().key("cards").gap(16.0).flex_wrap().items_start();
    for p in secrets::PROVIDERS.iter() {
        cards = cards.child(provider_card(s, cx, p));
    }
    let mut vault = panel(s, "vault").w_full().padding(22.0).gap(14.0);
    vault = vault.child(
        row()
            .gap(20.0)
            .items_center()
            .child(orb(54.0))
            .child(
                col()
                    .grow(1.0)
                    .gap(3.0)
                    .child(text("Where keys live").font(TextStyle::new(16.0, 400.0)).color(ink()))
                    .child(text("In the system keyring (Secret Service: GNOME Keyring or KWallet), unlocked with your login. Never in a plain file. Nothing leaves this machine except the API calls themselves.").font(small()).color(c("#8F8F97")).wrap()),
            ),
    );
    if s.legacy.found && !s.legacy.keys.is_empty() {
        vault = vault.child(rule()).child(
            row()
                .gap(12.0)
                .items_center()
                .child(text(format!("{} key(s) found in ~/.config/cloud-dictate/config.env", s.legacy.keys.len())).font(small()).color(ink2()).grow(1.0))
                .child(button("reimport", "Import them", |s: &mut Ui, _| s.onboarding = true)),
        );
    }
    col().gap(40.0).child(title("02 · Providers", "Who listens.", "Each provider is a key you hold. Lit means connected; a sunk card has no key yet.")).child(col().w_full().child(cue("Keys", cards)).child(cue("Vault", vault)))
}

// ---------------------------------------------------------------- Models

pub fn models(s: &Ui, _cx: &Cx<Ui>) -> El {
    let nodes: [(&'static str, &str, String); 5] = [
        ("mic", "Mic", "16 kHz mono".into()),
        ("asr", "Transcribe", short(&s.cfg.model).to_string()),
        ("clean", "Clean up", short(&s.cfg.cleanup.engine).to_string()),
        ("words", "Words", format!("{} · {}% match", count(s.cfg.words.len(), "word", "words"), s.cfg.fuzzy)),
        ("out", "Type", "wtype".into()),
    ];
    let mut rail = row().key("rail").w_full().justify_between().px(40.0);
    for (id, k, v) in nodes {
        let on = s.node == id;
        let key = format!("node-{id}");
        let mut o = orb(64.0);
        if on {
            o = o.shadow(0.0, 40.0, warm().alpha(0.35)).border(1.0, warm().alpha(0.5));
        }
        rail = rail.child(
            col()
                .key(key)
                .role("tab")
                .label(k)
                .checked(on)
                .gap(12.0)
                .items_center()
                .press_scale(0.95)
                .on_press(move |s: &mut Ui| s.node = id)
                .child(o)
                .child(text(k.to_uppercase()).font(TextStyle::new(10.5, 500.0).mono().tracking(1.3)).color(if on { warm() } else { faint() }))
                .child(text(v).font(mono(12.5)).color(if on { ink() } else { c("#8F8F97") })),
        );
    }
    let line = el().h(1.0).w_full().fill(warm().alpha(0.18)).mt(-96.0).mb(95.0);

    let detail: El = if s.node == "asr" {
        let mut list = panel(s, "asr-panel").w_full().py(8.0);
        let providers_tabs = ["All", "Deepgram", "Sarvam", "Fish Audio", "OpenRouter", "Groq"];
        list = list.child(
            row()
                .px(20.0)
                .py(14.0)
                .gap(16.0)
                .items_center()
                .flex_wrap()
                .child(col().grow(1.0).gap(3.0).child(text("Transcription model").font(TextStyle::new(18.0, 400.0)).color(ink())).child(text(format!("Pick the default ({}). {} and {} can each use their own.", hypr::pretty(&s.cfg, "dictate"), hypr::pretty(&s.cfg, "alt"), hypr::pretty(&s.cfg, "indic"))).font(small()).color(c("#8F8F97"))))
                .child(seg("asr-tabs", &providers_tabs, &s.model_tab, |s: &mut Ui, v: &str| {
                    s.model_tab = v.to_string();
                    if v == "OpenRouter" {
                        s.load_or_models();
                    }
                })),
        );
        let mut rows: Vec<(String, String, String, String)> = transcribers().into_iter().map(|(id, n, g, l, _)| (id.to_string(), n.to_string(), g.to_string(), l.to_string())).collect();
        let or: Vec<String> = if s.or_models.is_empty() { OPENROUTER_SEED.iter().map(|x| x.to_string()).collect() } else { s.or_models.clone() };
        for m in or.iter().take(14) {
            rows.push((format!("openrouter/{m}"), "Audio input through chat".into(), "Multilingual".into(), "per token".into()));
        }
        for (id, note, good, lat) in rows {
            let prov = providers::provider_of(&id).to_string();
            if s.model_tab != "All" && providers::label(&prov) != s.model_tab {
                continue;
            }
            let is_def = s.cfg.model == id;
            let is_alt = s.cfg.alt_model == id;
            let is_indic = s.cfg.indic_model == id;
            let has_key = secrets::has(&prov);
            let (a, b, c2) = (id.clone(), id.clone(), id.clone());
            let chip = |key: String, lab: String, on: bool, f: Box<dyn Fn(&mut Ui)>| {
                let mut ch = row().key(key).role("button").label(format!("Use with {lab}")).h(26.0).px(9.0).center().radius(8.0).on_press(move |s: &mut Ui| f(s)).child(text(lab).font(mono(11.0)).color(if on { c("#0B0B0C") } else { ink3() }));
                ch = if on { ch.fill(warm()).shadow(0.0, 12.0, warm().alpha(0.35)) } else { ch.border(1.0, white(0.08)).hover(white(0.05)) };
                ch
            };
            list = list.child(rule()).child(
                row()
                    .key(format!("m-{id}"))
                    .px(20.0)
                    .py(12.0)
                    .gap(14.0)
                    .items_center()
                    .fill(if is_def { warm().alpha(0.035) } else { Color::TRANSPARENT })
                    // Name over one line of facts, so the row fits a narrow window with its keys.
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(160.0)
                            .gap(3.0)
                            .child(text(providers::model_of(&id).to_string()).font(mono(13.0)).color(if is_def { warm() } else { ink() }).max_lines(1))
                            .child(text(format!("{} · {good} · {lat}", providers::label(&prov))).font(small()).color(ink2()).max_lines(1))
                            .child(text(note).font(small()).color(ink3()).max_lines(1)),
                    )
                    .child(if has_key { led(Some(ok())) } else { led(None) })
                    .child(row().gap(6.0).child(chip(format!("def-{id}"), hypr::pretty(&s.cfg, "dictate"), is_def, Box::new(move |s: &mut Ui| {
                        s.cfg.model = a.clone();
                        s.commit();
                    }))).child(chip(format!("alt-{id}"), hypr::pretty(&s.cfg, "alt"), is_alt, Box::new(move |s: &mut Ui| {
                        s.cfg.alt_model = b.clone();
                        s.commit();
                    }))).child(chip(format!("ind-{id}"), hypr::pretty(&s.cfg, "indic"), is_indic, Box::new(move |s: &mut Ui| {
                        s.cfg.indic_model = c2.clone();
                        s.commit();
                    })))),
            );
        }
        let note = if s.or_state.is_empty() { "OpenRouter models load from its live list once a key is saved, filtered to audio input.".to_string() } else { format!("OpenRouter: {}", s.or_state) };
        list.child(rule()).child(text(note).font(small()).color(ink3()).px(20.0).py(12.0))
    } else {
        let (t, d, cta, page) = match s.node {
            "mic" => ("Microphone", "Recorded at 16 kHz mono from the default PipeWire source. Pick the device and watch the level in Settings.", "Open Settings", Page::Settings),
            "clean" => ("Cleanup runs after every transcriber", "One engine polishes fillers, self-corrections and Hinglish the same way whichever model heard you. Pick it, or turn it off per model.", "Tune cleanup", Page::Cleanup),
            "words" => ("Your dictionary", "Sent to the transcriber as hints, given to the cleanup model, then matched locally so near misses get your exact spelling.", "Edit words", Page::Cleanup),
            _ => ("Typed with wtype", "Types into the focused app at 1 ms per key. If typing is blocked, the text goes to the clipboard and the overlay says so.", "Overlay & output", Page::Overlay),
        };
        panel(s, "node-panel").w_full().padding(28.0).child(
            row()
                .gap(24.0)
                .items_center()
                .flex_wrap()
                .child(col().grow(1.0).gap(6.0).child(text(t).font(TextStyle::new(22.0, 400.0).tracking(-0.5)).color(ink())).child(text(d).font(TextStyle::new(13.5, 400.0)).color(c("#8F8F97")).wrap().max_w(620.0)))
                .child(button_primary("node-go", cta, move |s: &mut Ui, _| super::go(s, page))),
        )
    };
    col().gap(44.0).child(title("03 · Models", "The path your voice takes.", "Light travels left to right. Click a stage to change what happens there.")).child(
            stage_card("model-stage", volt(), super::fx::VOLT)
                .child(col().w_full().pt(34.0).pb(8.0).child(rail).child(line))
                .child(rune::effect(super::fx::WIRE).effect_data([super::fx::VOLT, 0.25, 0.0, 0.0]).effect_bleed(30.0).pin(Some(96.0), Some(54.0), Some(96.0), None).h(24.0).inert()),
        )
        .child(col().w_full().child(cue("This stop", detail)))
}

// ---------------------------------------------------------------- Cleanup & words

pub fn cleanup(s: &Ui, _cx: &Cx<Ui>) -> El {
    let mut carts = row().key("carts").gap(12.0).flex_wrap().pt(10.0);
    for (id, note, lat) in CLEANERS {
        let on = s.cfg.cleanup.engine == id;
        let prov = if id == "off" { "None".to_string() } else { providers::label(providers::provider_of(id)).to_string() };
        let key = format!("cart-{}", id.replace('/', "-"));
        let base = if on { panel(s, &key).border(1.0, warm().alpha(0.3)).shadow(0.0, 40.0, warm().alpha(0.12)).offset(0.0, -10.0) } else { sunk().key(key.clone()).radius(18.0) };
        carts = carts.child(
            base.w(176.0)
                .h(150.0)
                .padding(16.0)
                .justify_between()
                .role("radio")
                .label(id)
                .checked(on)
                .motion(MORPH)
                .on_press(move |s: &mut Ui| {
                    s.cfg.cleanup.engine = id.to_string();
                    s.commit();
                })
                .child(row().w_full().justify_between().items_center().child(text(prov.to_uppercase()).font(TextStyle::new(10.5, 500.0).mono().tracking(1.3)).color(if on { warm() } else { c("#5A5A60") })).child(led(if on { Some(warm()) } else { None })))
                .child(col().gap(4.0).child(text(short(id).to_string()).font(mono(13.0)).color(if on { ink() } else { c("#8F8F97") }).max_lines(1)).child(text(note).font(small()).color(ink3()).wrap().max_lines(2)))
                .child(text(lat).font(mono(11.0)).color(faint())),
        );
    }

    let mut after = row().key("after").w_full().flex_wrap().gap(10.0).items_stretch();
    for (id, ..) in transcribers() {
        let on = s.cfg.cleanup.after.get(id).copied().unwrap_or(true);
        let state = if s.cfg.cleanup.engine == "off" || !on { "left raw" } else { "cleaned" };
        after = after.child(line(&format!("after-{id}"), short(id), &format!("{} · {state}", providers::label(providers::provider_of(id))), on, move |s: &mut Ui| {
            let v = s.cfg.cleanup.after.get(id).copied().unwrap_or(true);
            s.cfg.cleanup.after.insert(id.to_string(), !v);
            s.commit();
        }));
    }

    let r = &s.cfg.cleanup.rules;
    // (key, title, example, on, flip)
    type Rule = (&'static str, &'static str, &'static str, bool, fn(&mut Ui));
    let rules: [Rule; 5] = [
        ("r-fillers", "Remove fillers and false starts", "um, uh, repeated fragments", r.fillers, |s| s.cfg.cleanup.rules.fillers ^= true),
        ("r-corr", "Apply self-corrections", "“X, no wait, Y” keeps Y", r.corrections, |s| s.cfg.cleanup.rules.corrections ^= true),
        ("r-punct", "Spoken punctuation and layout", "“new line”, “comma”, “new paragraph”", r.punctuation, |s| s.cfg.cleanup.rules.punctuation ^= true),
        ("r-lists", "Lists only when dictated as lists", "Never turns prose into bullets", r.lists, |s| s.cfg.cleanup.rules.lists ^= true),
        ("r-hing", "Hindi as Hinglish", "Latin script, English words kept, for every model", r.hinglish, |s| s.cfg.cleanup.rules.hinglish ^= true),
    ];
    let mut style = row().key("style").w_full().flex_wrap().gap(10.0).items_stretch();
    style = style.child(setting("preset-row", "Cleanup strength", "Light strips fillers and fixes punctuation without rewording what you said", seg("preset", &["Verbatim", "Light", "Balanced", "Polished"], s.cfg.cleanup.strength(), |s: &mut Ui, v: &str| {
        s.cfg.cleanup.preset = v.to_string();
        s.commit();
    })));
    for (key, t, d, on, f) in rules {
        style = style.child(line(key, t, d, on, move |s: &mut Ui| {
            f(s);
            s.commit();
        }));
    }
    let custom_dirty = s.custom.text.trim() != s.cfg.cleanup.custom;
    let save_custom = |s: &mut Ui, tx: &mut Tx| {
        s.cfg.cleanup.custom = s.custom.text.trim().to_string();
        s.commit();
        s.toast(if s.cfg.cleanup.custom.is_empty() { "Cleanup instructions cleared" } else { "Cleanup instructions saved" }, true, tx);
    };
    style = style.child(
        col()
            .w_full()
            .px(4.0)
            .pt(8.0)
            .gap(8.0)
            .child(row().justify_between().items_center().child(text("Extra instructions for the cleanup model").font(body()).color(ink())).child(if custom_dirty { button_primary("custom-save", "Save", save_custom) } else { el() }))
            .child(
                well().w_full().min_h(64.0).padding(12.0).child(
                    text_input(&s.custom, TextStyle::new(13.0, 400.0))
                        .key("custom")
                        .w_full()
                        .color(ink())
                        .placeholder("e.g. Always write “OK” as “okay”.", faint())
                        .on_edit(|s: &mut Ui| &mut s.custom)
                        .on_submit(save_custom),
                ),
            ),
    );

    // The stage: one messy sentence, and what your rules do to it. Flip a rule below and watch
    // the words it removes burn away.
    let rr = &s.cfg.cleanup.rules;
    let engine_on = s.cfg.cleanup.engine != "off";
    // (heard, written, rule that changes it)
    let demo: [(&str, &str, u8); 13] = [
        ("um", "", 1),
        ("so", "So", 0),
        ("I think", "I think", 0),
        ("we should,", "", 2),
        ("no wait,", "", 2),
        ("we must", "we must", 0),
        ("ship", "ship", 0),
        ("echo scribe", "EchoScribe", 4),
        ("uh", "", 1),
        ("on friday", "on Friday", 0),
        ("comma", ",", 3),
        ("not monday", "not Monday", 0),
        ("full stop", ".", 3),
    ];
    let active = |rule: u8| match rule {
        1 => engine_on && rr.fillers,
        2 => engine_on && rr.corrections,
        3 => rr.punctuation,
        // The demo always spells its own name right: that's what your words are for.
        4 => true,
        _ => false,
    };
    let mut heard = row().flex_wrap().gaps(4.0, 7.0).items_center();
    let mut written = row().flex_wrap().gaps(4.0, 9.0).items_end();
    for (i, (h, w, rule)) in demo.into_iter().enumerate() {
        let hit = active(rule);
        heard = heard.child(text(h).font(mono(14.0)).color(if hit && w.is_empty() { ember() } else if hit { amber() } else { ink3() }).key(format!("heard-{i}")));
        let out = if hit || (rule == 0 && engine_on) { w } else { h };
        if out.is_empty() {
            continue;
        }
        let glue = hit && rule == 3;
        written = written.child(text(out).font(TextStyle::new(27.0, if hit { 600.0 } else { 450.0 }).tracking(-0.5).lh(40.0)).color(if hit { amber() } else { ink() }).ml(if glue { -9.0 } else { 0.0 }).key(format!("written-{i}-{hit}")).transition(rune::Transition::blur_replace()));
    }
    let burned = demo_count(&[(engine_on && rr.fillers, 2), (engine_on && rr.corrections, 2), (rr.punctuation, 2)]);
    let caret = el().w(2.0).h(28.0).radius(1.0).fill(ember()).shadow(0.0, 12.0, ember().alpha(0.8)).mb(6.0).looping(rune::LoopSpec::opacity(1.1, 0.0, 0.15, 1.0));
    let stage = el()
        .key("clean-stage")
        .w_full()
        .radius(26.0)
        .fill(c("#0B0B0E"))
        .radial_gradient([0.5, 1.0], [620.0, 260.0], [(0.0, ok().alpha(0.12)), (0.6, ok().alpha(0.02)), (1.0, Color::TRANSPARENT)])
        .border(1.0, white(0.07))
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: black(0.55), inset: false })
        .clip_rounded(26.0)
        .child(fx_layer(super::fx::AURORA, [super::fx::MINT, 0.05, 0.0, 0.0]).radius(26.0))
        .child(fx_layer(super::fx::GRAIN, [0.035, 0.0, 0.0, 0.0]).radius(26.0))
        .child(
            col()
                .w_full()
                .padding(28.0)
                .gap(14.0)
                .child(row().justify_between().items_center().child(row().gap(8.0).items_center().child(led(Some(ember()))).child(label("You said"))).child(label(&format!("{burned} things burned away"))))
                .child(heard)
                .child(row().gap(10.0).items_center().py(4.0).child(el().grow(1.0).h(1.0).fill(white(0.06))).child(el().size(9.0, 9.0).radius(2.0).rotate(std::f32::consts::FRAC_PI_4).fill(ember()).shadow(0.0, 10.0, ember())).child(el().grow(1.0).h(1.0).fill(white(0.06))))
                .child(row().gap(8.0).items_center().child(led(Some(ok()))).child(label(&format!("It writes · {}", short(&s.cfg.cleanup.engine)))))
                .child(row().w_full().items_end().gap(6.0).child(written.grow(1.0).min_w(0.0)).child(caret)),
        )
        .child(fx_layer(super::fx::BOLT, [0.0, super::fx::MINT, 0.3, 0.0]).radius(26.0));

    // Words
    let mut cloud = panel(s, "cloud").w_full().min_h(200.0).padding(28.0).gap(12.0);
    let mut chips = row().gap(12.0).flex_wrap();
    for (i, w) in s.cfg.words.iter().enumerate() {
        let depth = (i * 7) % 3;
        let mut chip = row()
            .key(format!("word-{}", w.word))
            .h(34.0)
            .pl(14.0)
            .pr(6.0)
            .gap(8.0)
            .items_center()
            .radius(11.0)
            .fill(c("#141417").alpha(0.8))
            .border(1.0, white(0.08))
            .shadow([6.0, 14.0, 24.0][depth], [14.0, 26.0, 40.0][depth], black([0.55, 0.65, 0.75][depth]))
            .mt([0.0, 10.0, 4.0][depth])
            .transition(rune::Transition::scale(0.8))
            .child(text(w.word.clone()).font(TextStyle::new(13.5, 400.0)).color(ink()));
        if !w.aliases.is_empty() {
            chip = chip.child(text(w.aliases.join(", ")).font(mono(11.0)).color(ink3()));
        }
        let ww = w.word.clone();
        chip = chip.child(
            row().key(format!("rm-{}", w.word)).role("button").label(format!("Remove {}", w.word)).size(22.0, 22.0).center().radius(6.0).hover(white(0.08)).on_press(move |s: &mut Ui| {
                let Some(i) = s.cfg.words.iter().position(|x| x.word == ww) else { return };
                let gone = s.cfg.words.remove(i);
                s.commit();
                s.toast_undo(format!("“{}” removed from your words", gone.word), move |s| {
                    s.cfg.words.insert(i.min(s.cfg.words.len()), gone.clone());
                    s.commit();
                });
            }).child(text("×").font(TextStyle::new(14.0, 400.0)).color(ink3())),
        );
        chips = chips.child(chip);
    }
    if s.cfg.words.is_empty() {
        chips = chips.child(text("No words yet. Add names and jargon it keeps getting wrong.").font(body()).color(ink3()));
    }
    cloud = cloud.child(chips);
    if !s.suggestions.is_empty() {
        let mut sug = row().gap(8.0).flex_wrap().items_center().child(text("Suggested from your dictations").font(small()).color(ink3()).mr(6.0));
        for (w, n) in &s.suggestions {
            let (add, skip) = (w.clone(), w.clone());
            sug = sug.child(
                row()
                    .key(format!("sug-{w}"))
                    .h(30.0)
                    .pl(12.0)
                    .pr(4.0)
                    .gap(6.0)
                    .items_center()
                    .radius(10.0)
                    .border(1.0, warm().alpha(0.25))
                    .fill(warm().alpha(0.05))
                    .child(text(w.clone()).font(TextStyle::new(13.0, 400.0)).color(warm()))
                    .child(text(format!("×{n}")).font(mono(10.5)).color(faint()))
                    .child(row().key(format!("sug-add-{w}")).role("button").label(format!("Add {w}")).h(22.0).px(8.0).center().radius(6.0).fill(warm().alpha(0.15)).hover(warm().alpha(0.25)).on_press(move |s: &mut Ui| {
                        s.cfg.words.push(Word { word: add.clone(), aliases: Vec::new() });
                        s.commit();
                        s.suggestions = crate::learn::suggestions(&s.cfg);
                    }).child(text("Add").font(TextStyle::new(11.5, 500.0)).color(warm())))
                    .child(row().key(format!("sug-skip-{w}")).role("button").label(format!("Dismiss {w}")).size(22.0, 22.0).center().radius(6.0).hover(white(0.08)).on_press(move |s: &mut Ui| {
                        s.cfg.dismissed_words.push(skip.clone());
                        s.commit();
                        s.suggestions = crate::learn::suggestions(&s.cfg);
                    }).child(text("×").font(TextStyle::new(13.0, 400.0)).color(ink3()))),
            );
        }
        cloud = cloud.child(rule()).child(sug);
    }
    cloud = cloud.child(row().justify_end().child(button("from-projects", "Suggest names from my projects", |s: &mut Ui, tx| {
        let n = crate::learn::from_projects(&s.cfg.project_dirs);
        s.suggestions = crate::learn::suggestions(&s.cfg);
        let dirs = s.cfg.project_dirs.join(", ");
        if n == 0 {
            s.toast(format!("No new project names in {dirs}"), false, tx);
        } else {
            s.toast(format!("Found {} in {dirs} · they're in the suggestions", count(n, "project name", "project names")), true, tx);
        }
    })));

    let add = row()
        .gap(12.0)
        .items_end()
        .flex_wrap()
        .child(
            col().grow(1.0).min_w(200.0).gap(8.0).child(text("Word").font(small()).color(c("#8F8F97"))).child(
                well().h(44.0).px(14.0).center_y().child(text_input(&s.word, TextStyle::new(14.0, 400.0)).key("word-in").w_full().single_line().color(ink()).placeholder("EchoScribe", faint()).on_edit(|s: &mut Ui| &mut s.word).on_submit(add_word)),
            ),
        )
        .child(
            col().grow(2.0).min_w(260.0).gap(8.0).child(text("Sounds like (optional, comma separated)").font(small()).color(c("#8F8F97"))).child(
                well().h(44.0).px(14.0).center_y().child(text_input(&s.alias, TextStyle::new(14.0, 400.0)).key("alias-in").w_full().single_line().color(ink()).placeholder("echo scribe, eko scribe", faint()).on_edit(|s: &mut Ui| &mut s.alias).on_submit(add_word)),
            ),
        )
        .child(button_primary("add-word", "Add word", add_word));

    let fz = s.cfg.fuzzy.clamp(75, 98);
    let fuzzy = row()
        .gap(14.0)
        .items_center()
        .child(text("Match close words at").font(TextStyle::new(12.5, 400.0)).color(c("#8F8F97")))
        .child(slider("fuzzy", (fz as f32 - 75.0) / 23.0, 180.0, |s: &mut Ui, t| {
            let v = (75.0 + t * 23.0).round() as u8;
            if v != s.cfg.fuzzy {
                s.cfg.fuzzy = v;
                s.commit();
            }
        }))
        .child(text(format!("{fz}%")).font(mono(13.0)).color(ink()).w(40.0));

    let preview = match s.history.first() {
        Some(e) => row()
            .gap(24.0)
            .flex_wrap()
            .child(panel(s, "heard").grow(1.0).min_w(300.0).padding(20.0).gap(10.0).child(label(&format!("Heard · {}", short(&e.model)))).child(text(e.raw.clone()).font(TextStyle::new(15.0, 400.0).lh(25.0)).color(c("#8F8F97")).wrap()))
            .child(
                panel(s, "typed")
                    .grow(1.0)
                    .min_w(300.0)
                    .padding(20.0)
                    .gap(10.0)
                    .child(label(&format!("Typed · {}", short(&e.cleanup))))
                    .child(text(e.text.clone()).font(TextStyle::new(15.0, 400.0).lh(25.0)).color(ink()).wrap())
                    .child(text(if e.fixes.is_empty() { "No dictionary matches".to_string() } else { e.fixes.join(" · ") }).font(mono(11.5)).color(warm().alpha(0.8)).wrap()),
            ),
        None => text("Your last dictation will show here, heard vs typed.").font(body()).color(ink3()),
    };

    col()
        .gap(48.0)
        .child(title("04 · Cleanup & words", "Say it messy. Get it clean.", "One cleanup engine polishes the transcript from every model the same way. Your words make sure names come out right."))
        .child(stage)
        .child(col().w_full().child(cue("Rules", style)).child(cue("Engine", carts)).child(cue("Clean up after", after)))
        .child(
            col()
                .gap(18.0)
                .child(row().justify_between().items_end().flex_wrap().gap(16.0).child(col().gap(8.0).child(label(&format!("Your words · {}", s.cfg.words.len()))).child(text("Names it should never get wrong.").font(display(28.0)).color(ink()))).child(fuzzy))
                .child(cloud)
                .child(add)
                .child(preview),
        )
}

/// How many of the demo's cuts are live: each `(rule on, cuts it makes)`.
fn demo_count(rules: &[(bool, usize)]) -> usize {
    rules.iter().filter(|r| r.0).map(|r| r.1).sum()
}

fn add_word(s: &mut Ui, tx: &mut Tx) {
    let w = s.word.text.trim().to_string();
    if w.is_empty() {
        s.toast("Type the word as it should be spelled", false, tx);
        return;
    }
    let aliases: Vec<String> = s.alias.text.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    s.cfg.words.retain(|x| x.word != w);
    s.cfg.words.push(Word { word: w.clone(), aliases });
    s.word.clear();
    s.alias.clear();
    s.commit();
    s.toast(format!("Added “{w}”"), true, tx);
}

// ---------------------------------------------------------------- Hotkeys

pub fn hotkeys(s: &Ui, _cx: &Cx<Ui>) -> El {
    let fkeys = ["Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11"];
    let bottom: [(&str, f32); 7] = [("Ctrl", 1.3), ("Super", 1.0), ("Alt", 1.1), ("Space", 5.2), ("Right Alt", 1.1), ("Menu", 1.0), ("Right Ctrl", 1.3)];
    // Keys that are the last cap of one of our shortcuts glow; the dictate key is the one to try.
    let lit: Vec<String> = hypr::ACTS.iter().filter_map(|a| hypr::caps(&hypr::combo(&s.cfg, a.id)).pop()).collect();
    let bound = |k: &str| lit.iter().any(|l| l == k);
    let talk = hypr::pretty(&s.cfg, "dictate");
    // Caps may shrink below their label's width so the board fits a narrow window.
    let mut top_row = row().gap(6.0).w_full();
    for k in fkeys {
        top_row = top_row.child(keycap(k, false, bound(k)).w(0.0).grow(1.0).min_w(0.0).px(0.0).h(44.0));
    }
    let mut bot_row = row().gap(6.0).w_full().mt(14.0);
    for (k, w) in bottom {
        let is_talk = k == talk;
        let down = is_talk && (s.held_key || s.listening());
        let mut cap = keycap(k, down, bound(k)).w(0.0).grow(w).min_w(0.0).px(7.0).h(64.0).items_end().justify_start().pb(10.0);
        if is_talk {
            cap = cap.key("rctrl").role("button").label("Hold to dictate").on_press(|s: &mut Ui| {
                if s.listening() { s.send(Cmd::Stop) } else { s.send(Cmd::Start { model: None, slot: None }) }
            });
        }
        bot_row = bot_row.child(cap);
    }
    let board = panel(s, "board").w_full().padding(28.0).child(top_row).child(bot_row).child(
        row().mt(16.0).child(text(if s.listening() { format!("Listening… let go of {talk} to send") } else { format!("Keys EchoScribe uses glow from underneath. Press {talk} on the board to try it; change any shortcut below.") }).font(mono(11.5)).color(ink3()).wrap().grow(1.0).min_w(0.0)),
    );

    let mut list = col().key("actions").w_full().gap(8.0);
    for a in hypr::ACTS {
        list = list.child(setting(&format!("a-{}", a.id), a.title, a.detail, super::hotkeys::field(s, a)));
        if a.id == "dictate" {
            let mut twice = row().gap(4.0).px(8.0);
            for k in hypr::caps(&hypr::combo(&s.cfg, "dictate")) {
                twice = twice.child(keycap(&k, false, false));
            }
            twice = twice.child(text("×2").font(mono(11.5)).color(ink3()));
            list = list.child(setting("a-lock", "Hands-free", "Double-tap the dictate shortcut, talk as long as you like, tap again to send", twice.items_center()));
        }
    }
    list = list.child(setting("a-cancel", "Cancel", "Drops the recording; nothing is typed", row().px(8.0).child(keycap("Esc", false, false))));

    let min = s.cfg.min_ms;
    let tail = s.cfg.release_tail_ms.min(500);
    let cap = s.cfg.max_seconds;
    let feel = col().key("feel").w_full().max_w(520.0).gap(20.0)
        .child(col().gap(12.0).child(row().justify_between().child(text("Ignore taps under").font(body()).color(ink())).child(text(format!("{min} ms")).font(mono(12.5)).color(ink()))).child(slider("min-ms", (min as f32 - 100.0) / 900.0, 300.0, |s: &mut Ui, t| {
            let v = ((100.0 + t * 900.0) / 50.0).round() as u32 * 50;
            if v != s.cfg.min_ms {
                s.cfg.min_ms = v;
                s.commit();
            }
        })))
        .child(
            col().gap(12.0)
                .child(row().justify_between().child(text("Keep listening after release").font(body()).color(ink())).child(text(format!("{tail} ms")).font(mono(12.5)).color(ink())))
                .child(slider("release-tail", tail as f32 / 500.0, 300.0, |s: &mut Ui, t| {
                    let v = ((t * 500.0) / 20.0).round() as u32 * 20;
                    if v != s.cfg.release_tail_ms {
                        s.cfg.release_tail_ms = v;
                        s.commit();
                    }
                }))
                .child(text("Captures your final syllable as you lift the key; ends immediately if you press again.").font(small()).color(ink3()).wrap()),
        )
        .child(col().gap(12.0).child(row().justify_between().child(text("Longest recording").font(body()).color(ink())).child(text(format!("{}:{:02}", cap / 60, cap % 60)).font(mono(12.5)).color(ink()))).child(slider("max-s", (cap as f32 - 30.0) / 570.0, 300.0, |s: &mut Ui, t| {
            let v = ((30.0 + t * 570.0) / 30.0).round() as u32 * 30;
            if v != s.cfg.max_seconds {
                s.cfg.max_seconds = v;
                s.commit();
            }
        })))
        .child(text("At the limit it transcribes what it has. Nothing is dropped.").font(small()).color(ink3()).wrap());

    let owned = if s.hotkeys_ok { "EchoScribe owns these keys: its file loads last and unbinds each key before binding it, so nothing else can hold them." } else { "Not loaded by Hyprland yet. Claim the shortcuts and EchoScribe takes these keys from whatever has them." };
    let bindings = col()
        .gap(12.0)
        .child(row().justify_between().items_center().flex_wrap().gap(12.0).child(col().gap(4.0).child(row().gap(8.0).items_center().child(led(Some(if s.hotkeys_ok { ok() } else { amber() }))).child(label("Hyprland"))).child(text(format!("{owned} Written to {}.", hypr::path().display())).font(small()).color(c("#8F8F97")).wrap().max_w(720.0))).child(button_primary("write-hypr", if s.hotkeys_ok { "Rewrite and reload" } else { "Claim the shortcuts" }, |s: &mut Ui, tx| {
            let done = hypr::install(&s.cfg);
            s.hotkeys_ok = hypr::installed();
            match (done, hypr::errors()) {
                (Err(e), _) => s.toast(format!("Couldn't write: {e}"), false, tx),
                (_, Some(e)) => s.toast(format!("Hyprland reports: {e}"), false, tx),
                (Ok(true), _) => s.toast("Shortcuts written and Hyprland reloaded", true, tx),
                (Ok(false), _) => {
                    hypr::reload();
                    s.toast("Already current · Hyprland reloaded", true, tx)
                }
            }
        })))
        .child(well().w_full().padding(16.0).child(text(hypr::render(&s.cfg)).font(mono(11.5).lh(19.0)).color(c("#8F8F97")).selectable(true)))
        .child(col().gap(4.0).pt(8.0).child(label("Window rules")).child(text("Add these to your Hyprland config so the actions palette floats in the centre and the overlay gets real glass.").font(small()).color(c("#8F8F97")).wrap()))
        .child(well().w_full().padding(16.0).child(text(hypr::RULES).font(mono(11.5).lh(19.0)).color(c("#8F8F97")).selectable(true)));

    col().gap(44.0).child(title("05 · Hotkeys", "Keys that listen.", "Click a shortcut, press the keys. EchoScribe takes them from whatever had them.")).child(col().w_full().child(cue("Keyboard", board)).child(cue("Actions", list)).child(cue("Feel", feel)).child(cue("Hyprland", bindings)))
}

// ---------------------------------------------------------------- Overlay settings

pub fn overlay_page(s: &Ui, _cx: &Cx<Ui>) -> El {
    let o = &s.cfg.overlay;
    let preview_phase = match s.phase.clone() {
        Phase::Idle => Phase::Listening { model: s.cfg.model.clone(), near_cap: false, mode: crate::engine::Mode::Dictate, app: "Slack".into(), persona: "Casual chat".into(), locked: false, paused: false, code: false, phone: false },
        p => p,
    };
    let fake = super::overlay::OverlayState { phase: preview_phase, levels: if s.listening() { s.levels[s.levels.len() - 22..].to_vec() } else { (0..22).map(|i| ((i as f32 * 0.9).sin() * (i as f32 * 0.37).cos()).abs() * 0.85 + 0.08).collect() }, secs: if s.listening() { 4.0 } else { 12.0 }, prefs: s.cfg.overlay.clone(), shown: true, live: String::new(), landed_at: None, keys: super::overlay::keys_of(&s.cfg) };
    let mut stage_box = well().key("ov-preview").w_full().h(260.0).radius(18.0).clip_rounded(18.0);
    for (i, w) in [60.0, 82.0, 45.0, 70.0, 90.0, 38.0, 66.0].iter().enumerate() {
        stage_box = stage_box.child(el().h(7.0).w(w * 5.0).radius(3.0).fill(c(if i % 3 == 0 { "#2E2E34" } else { "#1E1E22" })).absolute(60.0, 34.0 + i as f32 * 18.0));
    }
    let preview = stage_box.child(super::overlay::view_inner(&fake).pin(Some(0.0), if o.position == "Top" { Some(0.0) } else { None }, Some(0.0), if o.position == "Top" { None } else { Some(0.0) }));

    let segs = col().key("ov-shape").w_full().gap(10.0)
        
        .child(setting("ov-pos", "Position", "Edge of the screen", seg("pos", &["Bottom", "Top"], &o.position, |s: &mut Ui, v: &str| {
            s.cfg.overlay.position = v.into();
            s.commit();
            s.push_overlay_prefs();
        })))
        
        .child(setting("ov-size", "Size", "Capsule height", seg("size", &["Compact", "Regular", "Large"], &o.size, |s: &mut Ui, v: &str| {
            s.cfg.overlay.size = v.into();
            s.commit();
            s.push_overlay_prefs();
        })))
        
        .child(setting("ov-wave", "Waveform", "What moves while you speak", seg("wave", &["Bars", "Line", "Dot only"], &o.wave, |s: &mut Ui, v: &str| {
            s.cfg.overlay.wave = v.into();
            s.commit();
            s.push_overlay_prefs();
        })))
        
        .child(row().w_full().gap(10.0).flex_wrap().items_stretch().child(line("ov-result", "Show the result", "Widen to show the first words after typing", o.show_result, |s: &mut Ui| {
            s.cfg.overlay.show_result ^= true;
            s.commit();
            s.push_overlay_prefs();
        })).child(line("ov-dot", "Resting dot", "Keep a small dot on screen when idle", o.resting_dot, |s: &mut Ui| {
            s.cfg.overlay.resting_dot ^= true;
            s.commit();
            s.push_overlay_prefs();
        })));
    // Four live capsules, each burning in its own skin. Press one to wear it.
    let mut fun = row().key("ov-fun").w_full().flex_wrap().gap(12.0).items_stretch();
    for (name, blurb) in [
        ("Inferno", "Flames as tall as your voice is loud, with embers."),
        ("Storm", "Lightning crawls the edge and forks when you get loud."),
        ("Aurora", "A halo of colour flows round it and swells with you."),
        ("Minimal", "Dark glass and a soft light. Easiest on the GPU."),
    ] {
        let on = o.skin == name;
        let mut prefs = s.cfg.overlay.clone();
        prefs.skin = name.to_string();
        prefs.position = "Bottom".into();
        prefs.size = "Regular".into();
        let demo = super::overlay::OverlayState {
            phase: Phase::Listening { model: s.cfg.model.clone(), near_cap: false, mode: crate::engine::Mode::Dictate, app: name.to_string(), persona: "live".into(), locked: false, paused: false, code: false, phone: false },
            levels: (0..22).map(|i| ((i as f32 * 0.9 + name.len() as f32).sin() * (i as f32 * 0.37).cos()).abs() * 0.8 + 0.12).collect(),
            secs: 7.0,
            prefs,
            shown: true,
            live: String::new(),
            landed_at: None,
            keys: super::overlay::keys_of(&s.cfg),
        };
        let pick = name.to_string();
        let k = format!("skin-{name}");
        let k2 = k.clone();
        let mut tile = col()
            .key(k.clone())
            .role("radio")
            .label(name)
            .checked(on)
            .grow(1.0)
            .min_w(330.0)
            .radius(22.0)
            .fill(c("#070709"))
            .border(1.0, if on { ember().alpha(0.55) } else { white(0.06) })
            .box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: if on { 34.0 } else { 0.0 }, spread: 0.0, color: ember().alpha(if on { 0.22 } else { 0.0 }), inset: false })
            .clip_rounded(22.0)
            .motion(MORPH)
            .press_scale(0.97)
            .on_press(move |s: &mut Ui| {
                super::fx::touch(&k2);
                s.cfg.overlay.skin = pick.clone();
                s.commit();
                s.push_overlay_prefs();
            })
            .child(el().w_full().h(150.0).inert().child(super::overlay::view_inner(&demo).pin(Some(0.0), None, Some(0.0), Some(0.0)).h(150.0)))
            .child(
                row().px(18.0).pb(16.0).gap(10.0).items_start().child(voice(&k, on).mt(1.0)).child(
                    col().grow(1.0).min_w(0.0).gap(3.0).child(text(name).font(TextStyle::new(15.0, 600.0)).color(if on { ink() } else { ink2() })).child(text(blurb).font(small()).color(ink3()).wrap()),
                ),
            );
        if super::fx::touched(&k) {
            tile = tile.child(fx_layer(super::fx::TOUCH, [super::fx::EMBER, 1.0, 0.0, 0.0]).radius(22.0));
        }
        fun = fun.child(tile);
    }
    col().gap(40.0).child(title("06 · Overlay", "The light you see while you speak.", "A glass capsule at the edge of the screen that glows onto whatever is behind it. It never takes focus.")).child(preview).child(col().w_full().child(cue("Skin", fun)).child(cue("Shape", segs)))
}

pub fn import_legacy(s: &mut Ui, tx: &mut Tx) {
    let mut errs = Vec::new();
    for (p, k) in s.legacy.keys.clone() {
        match secrets::set(&p, &k) {
            Ok(()) => {
                if let Some(f) = s.keys.get_mut(p.as_str()) {
                    f.masked = Some(secrets::mask(&k));
                    f.state = KeyState::Saved;
                }
            }
            Err(e) => errs.push(e),
        }
    }
    if !errs.is_empty() {
        s.toast(errs.join("; "), false, tx);
        return;
    }
    if s.legacy.provider.as_deref() == Some("sarvam") {
        s.cfg.model = "sarvam/saaras:v4".into();
    } else if let Some(m) = &s.legacy.deepgram_model {
        s.cfg.model = format!("deepgram/{m}");
    }
    if let Some(h) = s.legacy.hinglish {
        s.cfg.cleanup.rules.hinglish = h;
    }
    if let Some(m) = s.legacy.max_seconds {
        s.cfg.max_seconds = m;
    }
    s.cfg.imported_legacy = true;
    s.commit();
    if let Err(e) = crate::config::scrub_legacy_keys() {
        s.toast(format!("Keys stored, but config.env could not be blanked: {e}"), false, tx);
    }
    // They're in the keyring now; offering to import them again would only re-apply old settings.
    s.legacy.keys.clear();
    s.onboard_done = true;
    for p in secrets::PROVIDERS {
        if secrets::has(p) {
            s.verify_key(p);
        }
    }
}
