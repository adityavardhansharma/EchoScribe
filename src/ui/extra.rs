//! The newer screens: Notes, the Ctrl+K jump palette, History with stats and editing, the full
//! Settings page, the four-step first run, and the Home banner (retry, spend, unsure words).

use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text, text_input};

use super::kit::*;
use super::pages::title;
use super::{Page, Ui};
use crate::config::{AppRule, Config, Macro};
use crate::engine::{Cmd, Phase};
use crate::{history, notes, providers, secrets, usage};

fn panel(key: &str) -> El {
    glass(key, 0.0)
}

fn field(label_text: &str, input: El) -> El {
    col().gap(8.0).grow(1.0).min_w(0.0).child(text(label_text).font(small()).color(c("#8F8F97"))).child(well().h(42.0).px(14.0).center_y().child(input))
}

fn line_input(edit: &rune::TextEdit, key: &str, ph: &str, mono_font: bool, access: fn(&mut Ui) -> &mut rune::TextEdit) -> El {
    text_input(edit, if mono_font { mono(13.0) } else { TextStyle::new(14.0, 400.0) }).key(key.to_string()).w_full().single_line().color(ink()).placeholder(ph, faint()).on_edit(access)
}

/// A line you can mute, bound to a config field.
fn toggle(key: &str, t: &str, d: &str, on: bool, flip: fn(&mut Config)) -> El {
    line(key, t, d, on, move |s: &mut Ui| {
        flip(&mut s.cfg);
        s.commit();
    })
}

/// One cue of the settings transcript: its lines flow across the width.
fn group(key: &str, name: &str, rows: Vec<El>) -> El {
    let mut b = row().key(key).w_full().flex_wrap().gap(10.0).items_stretch();
    for r in rows {
        b = b.child(r);
    }
    cue(name, b)
}

// ---------------------------------------------------------------- Home banner

/// Shown on Home above the pipeline: a failed dictation to retry, unsure words, the month's spend.
pub fn home_banner(s: &Ui) -> El {
    let mut b = row().key("banner").gap(12.0).flex_wrap();
    if s.can_retry {
        b = b.child(
            row()
                .key("retry")
                .h(40.0)
                .pl(16.0)
                .pr(6.0)
                .gap(12.0)
                .items_center()
                .radius(20.0)
                .fill(bad().alpha(0.07))
                .border(1.0, bad().alpha(0.3))
                .child(led(Some(bad())))
                .child(text("The last dictation didn't go through. Its audio is kept.").font(small()).color(ink2()))
                .child(button_primary("retry-btn", "Retry", |s: &mut Ui, _| {
                    s.send(Cmd::Retry);
                    s.can_retry = false;
                })),
        );
    }
    if let Phase::Done { unsure, .. } = &s.phase && !unsure.is_empty() {
        b = b.child(row().h(40.0).px(16.0).gap(10.0).items_center().radius(20.0).fill(warm().alpha(0.05)).border(1.0, warm().alpha(0.25)).child(text(format!("Not sure about: {}", unsure.join(", "))).font(small()).color(warm())));
    }
    if s.cfg.incognito {
        b = b.child(row().h(40.0).px(16.0).gap(10.0).items_center().radius(20.0).border(1.0, white(0.12)).child(led(None)).child(text("Incognito: nothing is kept or learned").font(small()).color(ink2())));
    }
    if let Some(f) = usage::used_fraction(s.cfg.budget).filter(|f| *f >= 0.8) {
        b = b.child(row().h(40.0).px(16.0).gap(10.0).items_center().radius(20.0).border(1.0, ember().alpha(0.35)).child(led(Some(ember()))).child(text(format!("{:.0}% of this month's budget used", f * 100.0)).font(small()).color(ink2())));
    }
    b
}

// ---------------------------------------------------------------- Home: microphones

/// Which microphone Right Ctrl uses, drawn as two devices with the light on the live one.
/// Shown once a phone is paired through EchoFiles; a click moves the light.
pub fn devices_strip(s: &Ui) -> El {
    let phones = crate::phone::phones();
    let Some(phone) = phones.iter().find(|p| p.online).or(phones.first()).cloned() else { return el() };
    let on_phone = s.cfg.mic == "phone";
    let listening = s.listening();
    let device = |key: &str, glyph: &str, name: String, detail: String, lit: bool, reachable: bool, pick: &'static str| {
        let mut d = row()
            .key(key.to_string())
            .role("radio")
            .label(name.clone())
            .checked(lit)
            .h(58.0)
            .pl(14.0)
            .pr(18.0)
            .gap(12.0)
            .items_center()
            .radius(18.0)
            .motion(MORPH)
            .press_scale(0.97)
            .child(
                row()
                    .size(32.0, 32.0)
                    .center()
                    .radius(10.0)
                    .fill(if lit { if listening { ember() } else { warm() } } else { white(0.05) })
                    .shadow(0.0, if lit { 22.0 } else { 0.0 }, (if listening { ember() } else { warm() }).alpha(0.55))
                    .child({
                        // Drawn, not typed: the UI font has no phone or laptop glyph.
                        let ink = if lit { c("#0B0B0C") } else { ink3() };
                        if glyph == "phone" {
                            el().size(11.0, 17.0).radius(3.0).border(1.6, ink).child(el().size(4.0, 1.5).radius(1.0).fill(ink).absolute(3.5, 12.5))
                        } else {
                            col().items_center().gap(1.0).child(el().size(15.0, 10.0).radius(2.0).border(1.6, ink)).child(el().size(19.0, 2.0).radius(1.0).fill(ink))
                        }
                    }),
            )
            .child(col().gap(1.0).child(text(name).font(TextStyle::new(13.5, 500.0)).color(if lit { ink() } else { ink2() })).child(text(detail).font(mono(10.5)).color(faint())));
        d = if lit { d.fill(warm().alpha(0.05)).border(1.0, warm().alpha(0.22)) } else { d.border(1.0, white(0.07)).hover(white(0.03)) };
        if reachable {
            d = d.on_press(move |s: &mut Ui| {
                s.cfg.mic = pick.to_string();
                s.commit();
            });
        } else {
            d = d.opacity(0.5);
        }
        d
    };
    // The link: a thin bar that lights toward the device in use.
    let wire = |lit: bool| el().w(54.0).h(2.0).radius(1.0).fill(if lit { warm().alpha(0.7) } else { white(0.08) }).motion(MORPH);
    let laptop_mic = s.mics.iter().find(|m| if s.cfg.mic.is_empty() || s.cfg.mic == "phone" { m.default } else { m.name == s.cfg.mic }).map(|m| m.label.clone()).unwrap_or_else(|| "Default input".into());
    row()
        .key("devices")
        .mt(20.0)
        .gap(0.0)
        .items_center()
        .self_center()
        .child(device("dev-laptop", "laptop", "This laptop".into(), laptop_mic.chars().take(28).collect(), !on_phone, true, ""))
        .child(wire(!on_phone))
        .child(
            col()
                .size(34.0, 34.0)
                .center()
                .radius(17.0)
                .border(1.0, white(0.1))
                .child(text("●").font(TextStyle::new(10.0, 600.0)).color(if crate::phone::bridged() { warm() } else { faint() })),
        )
        .child(wire(on_phone))
        .child(device(
            "dev-phone",
            "phone",
            phone.name.clone(),
            if !phone.online { "away".into() } else if phone.lan { "EchoConnect · Wi-Fi".into() } else { "EchoConnect · Bluetooth".into() },
            on_phone,
            phone.online || on_phone,
            "phone",
        ))
}

// ---------------------------------------------------------------- Notes

/// Keeps what's in the editor: writes the open note if its title or body changed. Called before
/// another note opens and when the page is left, so nothing typed is lost to a click.
pub fn flush_note(s: &mut Ui) -> bool {
    let (id, t, b) = (s.note_sel.clone(), s.note_title.text.clone(), s.note_body.text.clone());
    let changed = s.notes.iter().find(|n| n.id == id).is_some_and(|n| n.title != t || n.body != b);
    if changed {
        s.notes = notes::update(&id, |n| {
            n.title = t;
            n.body = b;
            n.at = history::now();
        });
    }
    changed
}

pub fn select_note(s: &mut Ui, id: &str) {
    if s.note_sel != id {
        flush_note(s);
    }
    s.note_sel = id.to_string();
    if let Some(n) = s.notes.iter().find(|n| n.id == id) {
        s.note_title.replace_text(n.title.clone());
        s.note_body.replace_text(n.body.clone());
    }
}

fn save_note(s: &mut Ui, tx: &mut Tx) {
    flush_note(s);
    s.toast("Note saved", true, tx);
}

pub fn notes_page(s: &Ui, _cx: &Cx<Ui>) -> El {
    let mut list = col().key("note-list").w(320.0).gap(6.0).child(
        row()
            .key("note-new")
            .role("button")
            .label("New note")
            .w_full()
            .h(44.0)
            .px(16.0)
            .gap(10.0)
            .items_center()
            .radius(14.0)
            .border(1.0, white(0.08))
            .hover(white(0.04))
            .press_scale(0.98)
            .mb(6.0)
            .on_press(|s: &mut Ui| {
                flush_note(s);
                let id = notes::add("Untitled", "", "note");
                s.notes = notes::load();
                select_note(s, &id);
            })
            .child(text("+").font(TextStyle::new(16.0, 500.0)).color(warm()))
            .child(text("New note").font(TextStyle::new(13.5, 500.0)).color(ink2())),
    );
    for n in &s.notes {
        let on = n.id == s.note_sel;
        let (day, time) = history::when(n.at);
        let id = n.id.clone();
        let preview: String = n.body.split_whitespace().take(16).collect::<Vec<_>>().join(" ");
        let kind = match n.kind.as_str() {
            "scratch" => "SCRATCHPAD",
            "long" => "RECORDING",
            "file" => "FILE",
            _ => "NOTE",
        };
        let mut card = col()
            .key(format!("note-{}", n.id))
            .role("button")
            .label(n.title.clone())
            .w_full()
            .padding(16.0)
            .gap(6.0)
            .radius(16.0)
            .motion(SNAP)
            .press_scale(0.98)
            .on_press(move |s: &mut Ui| select_note(s, &id))
            .child(row().justify_between().child(text(kind).font(TextStyle::new(10.0, 500.0).mono().tracking(1.2)).color(if on { warm() } else { faint() })).child(text(format!("{day} {time}")).font(mono(10.5)).color(faint())))
            .child(text(n.title.clone()).font(TextStyle::new(15.0, 500.0)).color(if on { ink() } else { ink2() }).max_lines(1))
            .child(text(if preview.is_empty() { "Empty".to_string() } else { preview }).font(small()).color(ink3()).max_lines(2));
        card = if on { card.fill(warm().alpha(0.06)).border(1.0, warm().alpha(0.2)) } else { card.hover(white(0.03)) };
        list = list.child(card);
    }
    let editor = match s.notes.iter().find(|n| n.id == s.note_sel) {
        None => stage_card("note-editor", amber(), super::fx::CREAM).grow(1.0).min_w(420.0).padding(28.0).child(text(format!("Pick a note. Dictate into the scratchpad with {}, or drop an audio file anywhere on this window.", crate::hypr::pretty(&s.cfg, "note"))).font(body()).color(ink3()).wrap()),
        Some(n) => {
            let body_md = n.body.clone();
            let full = notes::to_markdown(n);
            let summarize_src = n.body.clone();
            stage_card("note-editor", amber(), super::fx::CREAM)
                .grow(1.0)
                .min_w(420.0)
                .padding(28.0)
                .gap(18.0)
                .child(text_input(&s.note_title, TextStyle::new(26.0, 400.0).tracking(-0.8)).key("note-title").w_full().single_line().color(ink()).placeholder("Untitled", faint()).on_edit(|s: &mut Ui| &mut s.note_title).on_submit(save_note))
                .child(well().w_full().min_h(380.0).padding(18.0).child(text_input(&s.note_body, TextStyle::new(14.5, 400.0).lh(24.0)).key("note-body").w_full().color(ink()).placeholder("Nothing here yet.", faint()).on_edit(|s: &mut Ui| &mut s.note_body)))
                .child(
                    row()
                        .gap(10.0)
                        .flex_wrap()
                        .child(button("note-copy", "Copy", move |s: &mut Ui, tx| {
                            crate::output::copy(&body_md);
                            s.toast("Copied", true, tx);
                        }))
                        .child(button("note-export", "Save as Markdown", move |s: &mut Ui, tx| {
                            let p = crate::config::data_dir().join(format!("note-{}.md", history::now()));
                            match std::fs::write(&p, &full) {
                                Ok(()) => s.toast(format!("Saved {}", p.display()), true, tx),
                                Err(e) => s.toast(e.to_string(), false, tx),
                            }
                        }))
                        .child(button("note-sum", "Summarize", move |s: &mut Ui, _| {
                            let (cfg, src, id) = (s.cfg.clone(), summarize_src.clone(), s.note_sel.clone());
                            s.background(
                                move || providers::summarize(&cfg, &src),
                                move |s, r| match r {
                                    Ok(sum) => {
                                        flush_note(s);
                                        s.notes = notes::update(&id, |n| n.body = format!("{sum}\n\n{}", n.body));
                                        if s.note_sel == id {
                                            select_note(s, &id);
                                        }
                                        s.say("Summary added at the top", true);
                                    }
                                    Err(e) => s.say(e, false),
                                },
                            );
                        }))
                        .child(el().grow(1.0))
                        .child(if n.id == "scratch" {
                            danger("note-clear", "Clear scratchpad", |s: &mut Ui, _| {
                                flush_note(s);
                                let old = s.notes.iter().find(|n| n.id == "scratch").map(|n| n.body.clone()).unwrap_or_default();
                                if old.trim().is_empty() {
                                    return;
                                }
                                s.notes = notes::update("scratch", |n| n.body.clear());
                                select_note(s, "scratch");
                                s.toast_undo("Scratchpad cleared", move |s| {
                                    let old = old.clone();
                                    s.notes = notes::update("scratch", |n| n.body = if n.body.trim().is_empty() { old } else { format!("{old}\n\n{}", n.body) });
                                    if s.note_sel == "scratch" {
                                        s.note_sel.clear();
                                        select_note(s, "scratch");
                                    }
                                });
                            })
                        } else {
                            danger("note-del", "Delete", |s: &mut Ui, _| {
                                flush_note(s);
                                let id = s.note_sel.clone();
                                let Some(i) = s.notes.iter().position(|n| n.id == id) else { return };
                                let gone = s.notes[i].clone();
                                s.notes = notes::remove(&id);
                                s.note_sel.clear();
                                select_note(s, "scratch");
                                s.toast_undo(format!("“{}” deleted", gone.title), move |s| {
                                    let mut v = notes::load();
                                    v.insert(i.min(v.len()), gone.clone());
                                    notes::save(&v);
                                    s.notes = v;
                                    select_note(s, &gone.id);
                                });
                            })
                        })
                        .child(button_primary("note-save", "Save", save_note)),
                )
        }
    };
    let head = row()
        .gap(16.0)
        .items_end()
        .justify_between()
        .flex_wrap()
        .child(title("06 · Notes", "Think out loud.", "A scratchpad you can dictate into from anywhere, long recordings with their summaries, and transcribed files."))
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(chord(&s.cfg, "note", false))
                .child(text("note").font(small()).color(ink3()).mr(14.0))
                .child(chord(&s.cfg, "long", false))
                .child(text("long-form").font(small()).color(ink3())),
        );
    col().gap(36.0).child(head).child(row().gap(24.0).items_start().flex_wrap().child(list).child(editor))
}

// ---------------------------------------------------------------- Ctrl+K

pub struct Dest {
    pub name: &'static str,
    pub hint: &'static str,
    pub go: fn(&mut Ui),
}

pub const DESTS: [Dest; 24] = [
    Dest { name: "Keyboard shortcuts", hint: "?", go: |s| s.shortcuts_open = true },
    Dest { name: "Home", hint: "the stage", go: |s| super::go(s, Page::Home) },
    Dest { name: "Providers and API keys", hint: "keyring", go: |s| super::go(s, Page::Providers) },
    Dest { name: "Transcription models", hint: "pipeline", go: |s| super::go(s, Page::Models) },
    Dest { name: "Cleanup engine", hint: "words", go: |s| super::go(s, Page::Cleanup) },
    Dest { name: "Dictionary words", hint: "close matches", go: |s| super::go(s, Page::Cleanup) },
    Dest { name: "App rules", hint: "style", go: |s| {
        super::go(s, Page::Style);
        s.style_tab = "Apps";
    } },
    Dest { name: "Personalities", hint: "style", go: |s| {
        super::go(s, Page::Style);
        s.style_tab = "Personalities";
    } },
    Dest { name: "Command mode and actions", hint: "style", go: |s| {
        super::go(s, Page::Style);
        s.style_tab = "Actions";
    } },
    Dest { name: "Snippets", hint: "style", go: |s| {
        super::go(s, Page::Style);
        s.style_tab = "Snippets";
    } },
    Dest { name: "Notes", hint: "scratchpad", go: |s| super::go(s, Page::Notes) },
    Dest { name: "Hotkeys and Hyprland bindings", hint: "keys", go: |s| super::go(s, Page::Hotkeys) },
    Dest { name: "Overlay look", hint: "capsule", go: |s| super::go(s, Page::Overlay) },
    Dest { name: "History and stats", hint: "everything you said", go: |s| super::go(s, Page::History) },
    Dest { name: "Settings", hint: "everything else", go: |s| super::go(s, Page::Settings) },
    Dest { name: "Spending and budget", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Privacy";
    } },
    Dest { name: "Local model (offline)", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Devices";
    } },
    Dest { name: "Profiles", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Power";
    } },
    Dest { name: "Phone microphone and sync", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Devices";
    } },
    Dest { name: "Microphone picker", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Essentials";
    } },
    Dest { name: "Code mode and Hinglish", hint: "settings", go: |s| {
        super::go(s, Page::Settings);
        s.settings_tab = "Writing";
    } },
    Dest { name: "What left this machine", hint: "network log", go: |s| {
        super::advanced::open(s);
        s.adv_tab = "Network";
    } },
    Dest { name: "App log", hint: "advanced", go: |s| {
        super::advanced::open(s);
        s.adv_tab = "Log";
    } },
    Dest { name: "Diagnostics", hint: "doctor", go: |s| {
        super::advanced::open(s);
        s.adv_tab = "Diagnostics";
    } },
];

fn jump_matches(s: &Ui) -> Vec<usize> {
    // Every word typed must appear somewhere in the name or hint: "key api" finds the keys.
    let q = s.jump_q.text.to_lowercase();
    (0..DESTS.len())
        .filter(|i| {
            let hay = format!("{} {}", DESTS[*i].name, DESTS[*i].hint).to_lowercase();
            q.split_whitespace().all(|w| hay.contains(w))
        })
        .collect()
}

fn jump_key(s: &mut Ui, ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
    let m = jump_matches(s);
    // Typing narrows the list under the selection; keep it on a row that's still there.
    s.jump_sel = s.jump_sel.min(m.len().saturating_sub(1));
    match ev.key {
        rune::Key::Down => s.jump_sel = (s.jump_sel + 1).min(m.len().saturating_sub(1)),
        rune::Key::Up => s.jump_sel = s.jump_sel.saturating_sub(1),
        rune::Key::Escape => s.jump_open = false,
        rune::Key::Enter => {
            if let Some(i) = m.get(s.jump_sel) {
                (DESTS[*i].go)(s);
                s.jump_open = false;
            }
        }
        _ => return false,
    }
    true
}

pub fn jump(s: &Ui) -> El {
    let mut list = col().gap(2.0).padding(8.0);
    let found = jump_matches(s);
    let sel = s.jump_sel.min(found.len().saturating_sub(1));
    if found.is_empty() {
        list = list.child(text("Nothing by that name. Try a page, a setting or a feature.").font(small()).color(ink3()).px(14.0).py(12.0));
    }
    for (k, i) in found.into_iter().enumerate() {
        let d = &DESTS[i];
        let on = k == sel;
        let mut r = row()
            .key(format!("jump-{i}"))
            .role("option")
            .label(d.name)
            .h(42.0)
            .px(14.0)
            .items_center()
            .justify_between()
            .radius(10.0)
            .on_press(move |s: &mut Ui| {
                (DESTS[i].go)(s);
                s.jump_open = false;
            })
            .child(text(d.name).font(TextStyle::new(14.0, 500.0)).color(if on { c("#0B0B0C") } else { ink() }))
            .child(text(d.hint).font(mono(11.0)).color(if on { c("#3A3A40") } else { faint() }));
        r = if on { r.fill(c("#E4E6EA")) } else { r.hover(white(0.05)) };
        list = list.child(r);
    }
    let sheet = col()
        .key("jump")
        .w(560.0)
        .radius(20.0)
        .fill(c("#141416").alpha(0.96))
        .border(1.0, white(0.09))
        .shadow(30.0, 80.0, black(0.8))
        .clip_rounded(20.0)
        .modal(true, |s: &mut Ui| s.jump_open = false)
        .child(
            row().h(58.0).px(18.0).gap(12.0).items_center().child(text("⌕").font(TextStyle::new(18.0, 400.0)).color(ink3())).child(
                text_input(&s.jump_q, TextStyle::new(17.0, 400.0))
                    .key("jump-q")
                    .grow(1.0)
                    .single_line()
                    .color(ink())
                    .placeholder("Go to…", faint())
                    .on_edit(|s: &mut Ui| &mut s.jump_q)
                    .on_input_key(jump_key),
            ),
        )
        .child(rule())
        .child(col().w_full().max_h(440.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(list));
    row().key("jump-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).justify_center().items_start().pt(96.0).fill(black(0.5)).transition(rune::Transition::opacity()).child(sheet)
}

// ---------------------------------------------------------------- History

struct Stats {
    words_week: usize,
    wpm: f32,
    saved_min: f32,
    streak: usize,
    days: [usize; 7],
}

fn stats(entries: &[history::Entry]) -> Stats {
    let mut days = [0usize; 7];
    let (mut words, mut secs) = (0usize, 0f32);
    for e in entries {
        let ago = history::days_ago(e.at).max(0) as usize;
        let w = e.text.split_whitespace().count();
        if ago < 7 {
            days[6 - ago] += w;
            words += w;
            secs += e.seconds;
        }
    }
    let streak = days.iter().rev().take_while(|d| **d > 0).count();
    Stats { words_week: words, wpm: if secs > 1.0 { words as f32 / secs * 60.0 } else { 0.0 }, saved_min: (words as f32 / 40.0 - secs / 60.0).max(0.0), streak, days }
}

pub fn select_entry(s: &mut Ui, i: usize) {
    s.hist_sel = i;
    s.hist_editing = false;
    if let Some(e) = s.history.get(i) {
        s.hist_edit.replace_text(e.text.clone());
    }
}

/// `sarvam/sarvam-105b-conversations` → `sarvam-105b-conversations`; the provider is implied.
fn short_model(m: &str) -> String {
    match m {
        "" => "—".into(),
        "off" => "off".into(),
        _ => providers::model_of(m).to_string(),
    }
}

pub fn history_page(s: &Ui, _cx: &Cx<Ui>) -> El {
    let st = stats(&s.history);
    let max = *st.days.iter().max().unwrap_or(&1).max(&1) as f32;
    let mut bars = row().gap(8.0).items_end().h(64.0);
    for (i, d) in st.days.iter().enumerate() {
        let h = 4.0 + (*d as f32 / max) * 56.0;
        bars = bars.child(el().w(18.0).h(h).radius(5.0).fill(if i == 6 { ember() } else { white(0.14) }).shadow(0.0, if i == 6 { 14.0 } else { 0.0 }, ember().alpha(0.6)).motion(SNAP));
    }
    // The week, said as a sentence, beside its seven days.
    let mut say = row().flex_wrap().gaps(2.0, 7.0).items_end().grow(1.0).min_w(320.0);
    for (t, loud) in [
        ("This week you said".to_string(), false),
        (count(st.words_week, "word", "words"), true),
        ("at".to_string(), false),
        (format!("{:.0} a minute,", st.wpm), true),
        ("saved".to_string(), false),
        (count(st.saved_min.round() as usize, "minute", "minutes"), true),
        ("of typing, and kept a".to_string(), false),
        (format!("{}-day streak.", st.streak), true),
    ] {
        for w in t.split_whitespace() {
            say = say.child(text(w.to_string()).font(TextStyle::new(22.0, if loud { 600.0 } else { 400.0 }).tracking(-0.4).lh(33.0).features("'tnum' 1")).color(if loud { ink() } else { ink3() }));
        }
    }
    let strip = row().key("stats").w_full().gap(32.0).items_end().flex_wrap().child(say).child(col().gap(8.0).items_end().child(bars).child(text("last 7 days").font(mono(10.5)).color(faint())));

    let mut apps: Vec<String> = Vec::new();
    for e in &s.history {
        if !e.app.is_empty() && !apps.contains(&e.app) {
            apps.push(e.app.clone());
        }
    }
    let mut filters = row().gap(8.0).flex_wrap().child(chip_pill("hf-all", "All", s.hist_app.is_empty(), String::new()));
    for a in apps.iter().take(8) {
        filters = filters.child(chip_pill(&format!("hf-{a}"), a, &s.hist_app == a, a.clone()));
    }

    let q = s.search.text.to_lowercase();
    let items: Vec<(usize, &history::Entry)> = s.history.iter().enumerate().filter(|(_, e)| (q.is_empty() || e.text.to_lowercase().contains(&q)) && (s.hist_app.is_empty() || e.app == s.hist_app)).take(200).collect();
    // The reel: every dictation as a length of tape, oldest on the left. Press one to load it.
    let inks = [ember(), amber(), volt(), violet(), ok()];
    let mut tape = row().key("reel").w_full().h(34.0).gap(3.0).items_center();
    for (i, e) in items.iter().take(90).rev() {
        let on = *i == s.hist_sel;
        let idx = *i;
        let hue = inks[e.app.bytes().map(|b| b as usize).sum::<usize>() % inks.len()];
        let n = e.text.split_whitespace().count().max(1) as f32;
        tape = tape.child(
            el().key(format!("reel-{}", e.at))
                .grow(n)
                .min_w(4.0)
                .h(if on { 30.0 } else { 14.0 })
                .radius(4.0)
                .fill(if on { Color::WHITE } else { hue.alpha(0.75) })
                .shadow(0.0, if on { 18.0 } else { 0.0 }, hue)
                .motion(MORPH)
                .on_press(move |s: &mut Ui| select_entry(s, idx)),
        );
    }
    if items.is_empty() {
        tape = tape.child(el().grow(1.0).h(2.0).radius(1.0).fill(white(0.07)));
    }
    let mut list = col().key("timeline").w_full().gap(6.0);
    let mut last_day = String::new();
    for (i, e) in &items {
        let (day, time) = history::when(e.at);
        if day != last_day {
            list = list.child(text(day.to_uppercase()).font(TextStyle::new(10.5, 500.0).mono().tracking(1.3)).color(faint()).pl(32.0).pt(16.0).pb(6.0));
            last_day = day;
        }
        let on = *i == s.hist_sel;
        let idx = *i;
        let node = el().size(13.0, 13.0).radius(6.5).mt(18.0).fill(if on { warm() } else { c("#0B0B0C") }).border(1.0, warm().alpha(if on { 0.0 } else { 0.35 }));
        let node = if on { node.shadow(0.0, 18.0, warm().alpha(0.7)) } else { node };
        let mut card = col().grow(1.0).min_w(0.0).px(18.0).py(14.0).radius(16.0).gap(6.0).motion(SNAP);
        if on {
            card = card.fill(warm().alpha(0.06)).border(1.0, warm().alpha(0.18)).shadow(18.0, 40.0, black(0.6));
        }
        let meta = if e.app.is_empty() { format!("{time} · {}", e.mode) } else { format!("{time} · {} · {}", e.app, e.persona) };
        card = card
            .child(row().justify_between().gap(12.0).child(text(meta).font(mono(11.0)).color(faint()).max_lines(1)).child(text(format!("{:.2} s", e.latency_ms as f32 / 1000.0)).font(mono(11.0)).color(faint())))
            .child(text(e.text.clone()).font(TextStyle::new(14.0, 400.0).lh(22.0)).color(if on { c("#F2F0EC") } else { c("#B4B4BC") }).wrap().max_lines(3));
        list = list.child(row().key(format!("h-{}", e.at)).role("button").label(e.text.clone()).gap(22.0).on_press(move |s: &mut Ui| select_entry(s, idx)).child(node).child(card));
    }
    let matching = s.history.iter().filter(|e| (q.is_empty() || e.text.to_lowercase().contains(&q)) && (s.hist_app.is_empty() || e.app == s.hist_app)).count();
    if matching > items.len() {
        list = list.child(text(format!("The latest {} of {}. Search to find older ones.", items.len(), count(matching, "dictation", "dictations"))).font(small()).color(faint()).pl(32.0).pt(14.0));
    }
    if items.is_empty() {
        list = list.child(text(if s.history.is_empty() { format!("Nothing yet. Hold {} anywhere and speak.", crate::hypr::pretty(&s.cfg, "dictate")) } else { "Nothing matches.".to_string() }).font(body()).color(ink3()).pl(32.0).pt(20.0));
    }

    let detail = match s.history.get(s.hist_sel) {
        None => stage_card("hist-detail", volt(), super::fx::VOLT).padding(28.0).child(text("Select a dictation to see what it heard.").font(body()).color(ink3())),
        Some(e) => {
            let (day, time) = history::when(e.at);
            let at = e.at;
            let raw = e.raw.clone();
            // The word it was least sure of is the one most likely to need teaching.
            let first_word = e.unsure.first().cloned().unwrap_or_default();
            // Two rows of four equal columns, so the facts line up whatever their length.
            let meta = |k: &str, v: String| col().w(0.0).grow(1.0).min_w(0.0).gap(4.0).child(label(k)).child(text(v).font(TextStyle::new(13.5, 500.0)).color(ink()).wrap());
            let body: El = if s.hist_editing {
                well().w_full().min_h(120.0).padding(16.0).child(text_input(&s.hist_edit, TextStyle::new(17.0, 400.0).lh(27.0)).key("hist-edit").w_full().color(ink()).on_edit(|s: &mut Ui| &mut s.hist_edit))
            } else {
                text(e.text.clone()).font(TextStyle::new(24.0, 450.0).lh(35.0).tracking(-0.4)).color(ink()).wrap().selectable(true)
            };
            let mut reclean = row().gap(6.0).flex_wrap();
            for p in s.cfg.personalities.iter().take(6) {
                let (pid, pname) = (p.id.clone(), p.name.clone());
                let raw2 = raw.clone();
                reclean = reclean.child(button(&format!("rc-{}", p.id), &p.name, move |s: &mut Ui, _| {
                    let (cfg, persona) = (s.cfg.clone(), s.cfg.persona(&pid));
                    let (raw3, pname) = (raw2.clone(), pname.clone());
                    s.say(format!("Cleaning it up as {pname}…"), true);
                    s.background(
                        move || providers::cleanup(&cfg, &raw3, "", &persona, &AppRule::default(), "", None),
                        move |s, r| match r {
                            Ok(t) => {
                                let Some(e) = s.history.iter_mut().find(|e| e.at == at) else { return };
                                let before = std::mem::replace(&mut e.text, t.clone());
                                history::rewrite(&s.history);
                                s.hist_edit.replace_text(t);
                                s.toast_undo(format!("Cleaned up again as {pname}"), move |s| {
                                    if let Some(e) = s.history.iter_mut().find(|e| e.at == at) {
                                        e.text = before.clone();
                                    }
                                    history::rewrite(&s.history);
                                    s.hist_edit.replace_text(before.clone());
                                });
                            }
                            Err(e) => s.say(e, false),
                        },
                    );
                }));
            }
            stage_card("hist-detail", volt(), super::fx::VOLT)
                .padding(28.0)
                .gap(20.0)
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(label(&format!("{day} · {time}")).grow(1.0))
                        .child(danger("h-del", "Delete", move |s: &mut Ui, _| {
                            let Some(i) = s.history.iter().position(|x| x.at == at) else { return };
                            let gone = s.history.remove(i);
                            history::rewrite(&s.history);
                            select_entry(s, i.min(s.history.len().saturating_sub(1)));
                            s.toast_undo("Dictation deleted", move |s| {
                                s.history.insert(i.min(s.history.len()), gone.clone());
                                history::rewrite(&s.history);
                                select_entry(s, i);
                            });
                        }))
                        .child(if s.hist_editing {
                            button("h-cancel", "Cancel", move |s: &mut Ui, _| {
                                if let Some(e) = s.history.iter().find(|e| e.at == at) {
                                    s.hist_edit.replace_text(e.text.clone());
                                }
                                s.hist_editing = false;
                            })
                        } else {
                            el()
                        })
                        .child(button("h-edit", if s.hist_editing { "Save" } else { "Edit" }, move |s: &mut Ui, _| {
                            if s.hist_editing {
                                let t = s.hist_edit.text.clone();
                                if let Some(e) = s.history.iter_mut().find(|e| e.at == at) {
                                    e.text = t;
                                }
                                history::rewrite(&s.history);
                            }
                            s.hist_editing ^= true;
                        }))
                        .child(button_primary("h-insert", "Insert into last app", move |s: &mut Ui, tx| {
                            let t = s.hist_edit.text.clone();
                            tx.close_window();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_millis(400));
                                let _ = crate::output::deliver(&t, &AppRule::default(), true, false, 160);
                            });
                        })),
                )
                .child(body)
                .child(sunk().w_full().padding(16.0).gap(6.0).child(label("What it heard")).child(text(e.raw.clone()).font(TextStyle::new(13.0, 400.0).lh(21.0)).color(c("#8F8F97")).wrap()))
                .child(col().gap(10.0).child(label("Clean it up again as")).child(reclean))
                .child(
                    col()
                        .w_full()
                        .gap(20.0)
                        .child(
                            row()
                                .w_full()
                                .gap(20.0)
                                .child(meta("App", if e.app.is_empty() { "—".into() } else { format!("{} · {}", e.app, e.group) }))
                                .child(meta("Voice", if e.persona.is_empty() { e.mode.clone() } else { format!("{} · {}", e.persona, e.mode) }))
                                .child(meta("Transcriber", short_model(&e.model)))
                                .child(meta("Cleanup", short_model(&e.cleanup))),
                        )
                        .child(
                            row()
                                .w_full()
                                .gap(20.0)
                                .child(meta("Spoken", format!("{:.1} s", e.seconds)))
                                .child(meta("Round trip", format!("{:.2} s", e.latency_ms as f32 / 1000.0)))
                                .child(meta("Words fixed", if e.fixes.is_empty() { "none".into() } else { e.fixes.join(", ") }))
                                .child(meta("Unsure", if e.unsure.is_empty() { "none".into() } else { e.unsure.join(", ") })),
                        ),
                )
                .child(button("h-word", "Teach it a word from this", move |s: &mut Ui, _| {
                    s.word.replace_text(first_word.clone());
                    s.word.focused = true;
                    super::go(s, Page::Cleanup);
                }))
        }
    };
    let search = well().w(300.0).h(42.0).px(14.0).center_y().child(text_input(&s.search, TextStyle::new(13.5, 400.0)).key("search").w_full().single_line().color(ink()).placeholder("Search what you said", faint()).on_edit(|s: &mut Ui| &mut s.search));
    let kept = if s.cfg.incognito { "Incognito is on: nothing new is kept.".to_string() } else if s.cfg.history_days == 0 { "History is off.".to_string() } else { format!("Kept {} days on this machine{}. Audio is never kept.", s.cfg.history_days, if s.cfg.encrypt_history { ", encrypted" } else { "" }) };
    col()
        .gap(28.0)
        .child(
            row().justify_between().items_end().flex_wrap().gap(20.0).child(title("08 · History", "Everything you said.", &kept)).child(row().gap(10.0).items_center().child(search).child(button("h-export", "Export", |s: &mut Ui, tx| match history::export(&s.history) {
                Ok(p) => s.toast(format!("Saved {}", p.display()), true, tx),
                Err(e) => s.toast(e.to_string(), false, tx),
            }))),
        )
        .child(col().w_full().gap(14.0).child(tape).child(row().justify_between().child(text("oldest").font(mono(10.5)).color(faint())).child(text("each length is one dictation · press one to load it").font(mono(10.5)).color(faint())).child(text("now").font(mono(10.5)).color(faint()))).child(detail.mt(8.0)))
        .child(col().w_full().child(cue("This week", strip)).child(cue("Everything", col().w_full().gap(14.0).child(filters).child(list))))
}

fn chip_pill(key: &str, name: &str, on: bool, value: String) -> El {
    let mut p = row()
        .key(key.to_string())
        .role("radio")
        .label(name.to_string())
        .checked(on)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(9.0)
        .motion(SNAP)
        .on_press(move |s: &mut Ui| s.hist_app = value.clone())
        .child(text(name.to_string()).font(TextStyle::new(12.5, 500.0)).color(if on { c("#0B0B0C") } else { ink2() }));
    p = if on { p.fill(c("#E4E6EA")).gradient(Color::WHITE, c("#CFD1D6")) } else { p.border(1.0, white(0.09)).hover(white(0.05)) };
    p
}

// ---------------------------------------------------------------- Settings

pub const SETTINGS_TABS: [&str; 5] = ["Essentials", "Writing", "Devices", "Privacy", "Power"];

pub fn settings(s: &Ui, _cx: &Cx<Ui>) -> El {
    let on = s.cfg.enabled;
    let knob = el()
        .size(56.0, 56.0)
        .radius(28.0)
        .fill(c("#8E9198"))
        .radial_gradient([0.35, 0.28], 50.0, [(0.0, Color::WHITE), (0.3, c("#D2D4D9")), (0.75, c("#6B6E75")), (1.0, c("#3A3C42"))])
        .shadow(8.0, 16.0, black(0.8))
        .absolute(if on { 70.0 } else { 6.0 }, 6.0)
        .motion(rune::Spring::new(0.5, 0.3));
    let mut big = el()
        .key("master")
        .role("switch")
        .label("Dictation")
        .checked(on)
        .focusable(true)
        .size(132.0, 68.0)
        .radius(34.0)
        .motion(rune::Spring::new(0.5, 0.0))
        .on_press(|s: &mut Ui| {
            s.cfg.enabled ^= true;
            s.commit();
        })
        .child(if on { rune::effect(super::fx::FIRE).effect_data([0.32, super::fx::EMBER, 46.0, 8.0]).effect_bleed(70.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(34.0).inert() } else { el() })
        .child(knob);
    big = if on { big.fill(ember()).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, c("#FF5A2E")), (1.0, amber())]).shadow(0.0, 44.0, ember().alpha(0.45)) } else { big.fill(c("#08080A")).border(1.0, white(0.07)) };
    let head = row()
        .gap(40.0)
        .items_center()
        .flex_wrap()
        .child(col().grow(1.0).min_w(300.0).child(title(
            "09 · Settings",
            if on { "Dictation is on." } else { "Dictation is off." },
            &if on { format!("Hold {} anywhere to speak. Ctrl K finds any setting.", crate::hypr::pretty(&s.cfg, "dictate")) } else { "Hotkeys do nothing until you switch it back on.".to_string() },
        )))
        .child(big);

    let c2 = &s.cfg;
    let general = group(
                "g-general",
        "General",
        vec![
            line("s-login", "Start at login", "Runs as a systemd user service", s.autostart, |s: &mut Ui| {
                let want = !s.autostart;
                match crate::autostart::set(want) {
                    Ok(()) => s.autostart = want,
                    Err(e) => s.say(e, false),
                }
            }),
            toggle("s-sounds", "Sounds", "Soft tones on start, stop and errors", c2.sounds, |c| c.sounds ^= true),
            toggle("s-space", "Add a space after each dictation", "Used when the text around the cursor can't be read", c2.add_space, |c| c.add_space ^= true),
            toggle("s-theme", "Follow the Omarchy theme", "Stage and ink from your theme; the light stays warm", c2.follow_theme, |c| {
                c.follow_theme ^= true;
                crate::theme::apply(c.follow_theme);
            }),
            toggle("s-motion", "Reduce motion", "Fades instead of springs; effects off", c2.reduce_motion, |c| c.reduce_motion ^= true),
        ],
    );
    let paste = c2.paste_over;
    let speed = group(
                "g-speed",
        "Speed",
        vec![
            toggle("s-live", "Live words", "With Deepgram or Sarvam, words stream while you speak so the transcript is ready on release", c2.live_text, |c| c.live_text ^= true),
            toggle("s-spec", "Clean up while you talk", "Finished sentences are polished before you let go", c2.speculate, |c| c.speculate ^= true),
            toggle("s-preroll", "Warm microphone", "Keeps a 0.6 s buffer so your first word is never clipped. The mic stays open.", c2.preroll, |c| c.preroll ^= true),
            toggle("s-race", "Race two transcribers", "Short clips go to two providers; the first answer wins. Costs about double.", c2.race, |c| c.race ^= true),
            toggle("s-indic", "Indic model for Hinglish voices", "Apps whose personality writes Hinglish use your Indic model", c2.route_indic, |c| c.route_indic ^= true),
            setting(
                "s-paste",
                "Paste long text",
                &format!("Typed text longer than {paste} characters is pasted instead, so it appears at once"),
                slider("paste-over", (paste as f32 - 40.0) / 460.0, 200.0, |s: &mut Ui, t| {
                    let v = ((40.0 + t * 460.0) / 20.0).round() as usize * 20;
                    if v != s.cfg.paste_over {
                        s.cfg.paste_over = v;
                        s.commit();
                    }
                }),
            ),
        ],
    );
    let context = group(
                "g-context",
        "Context",
        vec![
            toggle("s-caret", "Read around the cursor", "Spacing and capitals that fit, and never dictating into password fields (AT-SPI)", c2.caret_context, |c| c.caret_context ^= true),
            toggle("s-voice", "Voice commands", "“delete that”, “press enter”, “make that shorter”, and configured “run …” macros", c2.voice_commands, |c| c.voice_commands ^= true),
            toggle("s-learn", "Learn from my corrections", "A word you fix right after dictating becomes a suggestion", c2.learn_edits, |c| c.learn_edits ^= true),
            toggle("s-reply", "Reply context", "Write mode reads the clipboard as the message you're answering", c2.reply_context, |c| c.reply_context ^= true),
            toggle("s-title", "Share the window title", "Sent with cleanup so names in subjects and chats are spelled right", c2.share_title, |c| c.share_title ^= true),
            toggle("s-screen", "Read names on screen", "OCR of the focused window as a spelling hint (grim + tesseract). Nothing is stored.", c2.screen_context, |c| c.screen_context ^= true),
        ],
    );
    let days = match c2.history_days {
        0 => "Off",
        7 => "7 days",
        30 => "30 days",
        _ => "Forever",
    };
    let privacy = group(
                "g-privacy",
        "Privacy",
        vec![
            toggle("s-incog", "Incognito", &format!("Nothing is kept or learned, no hooks run · {}", crate::hypr::pretty(&s.cfg, "incognito")), c2.incognito, |c| c.incognito ^= true),
            toggle("s-redact", "Mask secrets", "Card numbers, codes and keys are masked before any model sees the text, then restored", c2.redact, |c| c.redact ^= true),
            toggle("s-enc", "Encrypt history", "With a key kept in your keyring", c2.encrypt_history, |c| c.encrypt_history ^= true),
            setting("s-keep", "Keep history for", "Text only, on this machine", seg("keep", &["Off", "7 days", "30 days", "Forever"], days, |s: &mut Ui, v: &str| {
                s.cfg.history_days = match v {
                    "Off" => 0,
                    "7 days" => 7,
                    "30 days" => 30,
                    _ => 36500,
                };
                s.commit();
            })),
            setting("s-clear", "Clear history", &format!("Deletes {} from this machine.", count(s.history.len(), "saved dictation", "saved dictations")), danger("clear-h", "Clear", |s: &mut Ui, _| {
                // Held in memory until the toast goes, so a misclick costs nothing.
                let kept = history::load(0);
                if kept.is_empty() {
                    return;
                }
                history::clear();
                s.history.clear();
                s.toast_undo(format!("{} cleared", count(kept.len(), "dictation", "dictations")), move |s| {
                    history::rewrite(&kept);
                    s.history = history::load(s.cfg.history_days);
                });
            })),
        ],
    );

    // Right column.
    let lv = s.levels.last().copied().unwrap_or(0.0);
    let mut vu = row().gap(3.0).h(14.0).w_full();
    for i in 0..32 {
        let lit_on = (i as f32 / 32.0) < lv;
        let colr = if i < 22 { warm() } else if i < 28 { c("#FFB070") } else { ember() };
        vu = vu.child(el().grow(1.0).h(14.0).radius(2.0).fill(if lit_on { colr } else { c("#141416") }));
    }
    // The mic picker: PipeWire inputs, plus the phone when EchoConnect is reachable.
    let mut picker = col().w_full().px(4.0).py(6.0).gap(6.0).child(row().justify_between().items_center().child(text("Input").font(body()).color(ink())).child(button("mic-refresh", "Refresh", |s: &mut Ui, _| s.mics = crate::audio::mics())));
    let mic_row = |key: String, name: String, detail: String, on: bool, enabled: bool, value: String| {
        let mut r = row()
            .key(key)
            .role("radio")
            .label(name.clone())
            .checked(on)
            .h(46.0)
            .px(14.0)
            .gap(12.0)
            .items_center()
            .radius(12.0)
            .motion(SNAP)
            .child(el().size(10.0, 10.0).radius(5.0).fill(if on { warm() } else { c("#2A2A2F") }).shadow(0.0, if on { 12.0 } else { 0.0 }, warm().alpha(0.6)))
            .child(col().grow(1.0).min_w(0.0).child(text(name).font(TextStyle::new(13.5, 500.0)).color(if on { ink() } else { ink2() }).max_lines(1)).child(text(detail).font(small()).color(ink3()).max_lines(1)));
        r = if on { r.fill(warm().alpha(0.06)).border(1.0, warm().alpha(0.2)) } else { r.hover(white(0.03)) };
        if enabled {
            r.on_press(move |s: &mut Ui| {
                s.cfg.mic = value.clone();
                s.commit();
            })
        } else {
            r.opacity(0.45)
        }
    };
    let default_label = s.mics.iter().find(|m| m.default).map(|m| m.label.clone()).unwrap_or_else(|| "whatever PipeWire picks".into());
    picker = picker.child(mic_row("mic-default".into(), "Follow the system".into(), format!("whatever PipeWire's default is · now {default_label}"), c2.mic.is_empty(), true, String::new()));
    for m in &s.mics {
        picker = picker.child(mic_row(format!("mic-{}", m.name), m.label.clone(), if m.default { "always this one · it's also the system default now".into() } else { "always this one".into() }, c2.mic == m.name, true, m.name.clone()));
    }
    let phone_now = crate::phone::online();
    picker = picker.child(mic_row(
        "mic-phone".into(),
        match &phone_now {
            Some(p) => format!("Phone · {}", p.name),
            None => "Phone (EchoConnect)".into(),
        },
        match (&phone_now, crate::phone::bridged()) {
            (Some(p), _) => format!("over {} through EchoFiles · {} starts its mic", if p.lan { "Wi-Fi" } else { "Bluetooth" }, crate::hypr::pretty(&s.cfg, "dictate")),
            (None, true) => "EchoFiles is linked; open EchoConnect on the phone".into(),
            (None, false) => "needs EchoFiles running and EchoConnect paired".into(),
        },
        c2.mic == "phone",
        phone_now.is_some() || c2.mic == "phone",
        "phone".into(),
    ));
    let mic = group(
                "g-mic",
        "Microphone",
        vec![
            picker,
            setting("s-mic", "Test", "Speak for four seconds; the result types into whatever is focused", button("test-mic", "Test for 4 s", |s: &mut Ui, _| s.send(Cmd::Test(4)))),
            col().w_full().px(4.0).py(6.0).gap(10.0).child(text("Level").font(body()).color(ink())).child(vu),
            toggle("s-boost", "Whisper mode", "Lifts quiet speech before it's sent", c2.whisper_boost, |c| c.whisper_boost ^= true),
            toggle("s-silence", "Silence guard", "Trims silence before upload, skips clips with no speech, drops invented “Thank you.”", c2.silence_guard, |c| c.silence_guard ^= true),
        ],
    );
    let text_group = group(
                "g-text",
        "Text",
        vec![
            toggle("s-punct", "Spoken punctuation", "“comma”, “question mark”, “new paragraph”, “open quote” — works with cleanup off too", c2.spoken_punctuation, |c| c.spoken_punctuation ^= true),
            toggle("s-back", "Backtracking", "“scratch that” drops the last sentence; “2 pm, actually 3 pm” keeps 3 pm", c2.backtrack, |c| c.backtrack ^= true),
            toggle("s-num", "Numbers as digits", "“twenty three” → 23, “three thirty pm” → 3:30 PM, “fifty dollars” → $50; one to nine stay words in prose", c2.numerals, |c| c.numerals ^= true),
            toggle("s-addr", "Emails and links", "“ravi at echo dot dev” → ravi@echo.dev, “github dot com slash x” → github.com/x", c2.addresses, |c| c.addresses ^= true),
            toggle("s-spell", "Spelling mode", "“spell r a v i” or “spell romeo alpha victor india” types one word and learns it", c2.spelling, |c| c.spelling ^= true),
        ],
    );
    let code_label = match c2.code_mode.as_str() {
        "on" => "Everywhere",
        "off" => "Off",
        _ => "Editors and terminals",
    };
    let lang = group(
                "g-lang",
        "Code and Hinglish",
        vec![
            setting(
                "s-code",
                "Code mode",
                &format!("“camel case user id” → userId, “snake case”, “double equals”, “fat arrow”; your repo, branch and file names as spelling hints · {}", crate::hypr::pretty(&s.cfg, "code")),
                seg("code-mode", &["Editors and terminals", "Everywhere", "Off"], code_label, |s: &mut Ui, v: &str| {
                    s.cfg.code_mode = match v {
                        "Everywhere" => "on",
                        "Off" => "off",
                        _ => "auto",
                    }
                    .into();
                    s.commit();
                }),
            ),
            toggle("s-hinglish", "Hinglish", &format!("Everything comes out as Latin-script Hinglish, heard by your Indic model, whatever the app's personality · {}", crate::hypr::pretty(&s.cfg, "hinglish")), c2.hinglish, |c| c.hinglish ^= true),
        ],
    );
    let m = &s.usage;
    let mut spend_rows = col().gap(6.0);
    for (p, cost) in m.breakdown() {
        spend_rows = spend_rows.child(row().justify_between().child(text(providers::label(&p)).font(small()).color(ink2())).child(text(format!("${cost:.2}")).font(mono(12.0)).color(ink())));
    }
    let budget = c2.budget;
    let spending = group(
                "g-spend",
        "Spending",
        vec![
            col().w_full()
                .px(4.0)
                .py(6.0)
                .gap(12.0)
                .child(row().items_end().gap(10.0).child(text(format!("${:.2}", m.cost())).font(display(34.0)).color(ink())).child(text(format!("this month · {} calls · estimated", m.calls)).font(small()).color(ink3()).pb(6.0)))
                .child(spend_rows),
            setting(
                "s-budget",
                "Monthly budget",
                &if budget > 0.0 { format!("${budget:.0} · warns at 80%") } else { "None".to_string() },
                slider("budget", budget / 50.0, 200.0, |s: &mut Ui, t| {
                    let v = (t * 50.0).round();
                    if (v - s.cfg.budget).abs() >= 1.0 {
                        s.cfg.budget = v;
                        s.commit();
                    }
                }),
            ),
            toggle("s-block", "Stop at the budget", "Cloud calls pause until next month or a higher budget", c2.budget_block, |c| c.budget_block ^= true),
        ],
    );
    let local_ok = providers::local_available();
    let local = group(
                "g-local",
        "Local model",
        vec![
            col().w_full()
                .px(4.0)
                .py(6.0)
                .gap(12.0)
                .child(row().gap(10.0).items_center().child(led(Some(if local_ok { ok() } else { c("#3A3A40") }))).child(text(if local_ok { "Ready. Used when you're offline, as a fallback, and for apps marked local-only." } else { "Not set up. Install whisper.cpp and download a model to dictate offline." }).font(small()).color(ink2()).wrap().grow(1.0)))
                .child(row().gap(12.0).flex_wrap().child(field("whisper.cpp binary", line_input(&s.l_bin, "l-bin", "whisper-cli", true, |s| &mut s.l_bin))).child(field("Model file", line_input(&s.l_model, "l-model", "~/.local/share/whisper/ggml-base.en.bin", true, |s| &mut s.l_model))))
                .child(row().justify_end().child(button("l-save", "Save", |s: &mut Ui, tx| {
                    s.cfg.local_bin = s.l_bin.text.trim().to_string();
                    s.cfg.local_model = s.l_model.text.trim().to_string();
                    s.commit();
                    providers::set_local(&s.cfg.local_bin, &s.cfg.local_model);
                    s.toast(if providers::local_available() { "Local model ready" } else { "Saved, but the model or binary wasn't found" }, providers::local_available(), tx);
                }))),
        ],
    );
    let mut profiles = row().gap(8.0).flex_wrap();
    for p in &c2.profiles {
        let name = p.name.clone();
        let current = c2.profile == p.name;
        profiles = profiles.child(button(&format!("pf-{}", p.name), &if current { format!("● {}", p.name) } else { p.name.clone() }, move |s: &mut Ui, _| {
            s.send(Cmd::Profile(name.clone()));
            s.cfg.apply_profile(&name);
        }));
    }
    if c2.profiles.is_empty() {
        profiles = profiles.child(text("No profiles yet.").font(small()).color(ink3()));
    }
    let profile_group = group(
                "g-profiles",
        "Profiles",
        vec![col().w_full().px(4.0).py(6.0).gap(12.0).child(text("A profile keeps your models, voices, app rules and words. Switch for work, personal or a client.").font(small()).color(ink3()).wrap()).child(profiles).child(
            row().gap(10.0).items_end().child(field("Save current as", line_input(&s.profile_name, "pf-name", "Work", false, |s| &mut s.profile_name))).child(button_primary("pf-save", "Save", |s: &mut Ui, tx| {
                let n = s.profile_name.text.trim().to_string();
                if n.is_empty() {
                    s.toast("Name the profile first: Work, Personal…", false, tx);
                    return;
                }
                s.cfg.snapshot(&n);
                s.profile_name.clear();
                s.commit();
                s.toast(format!("Profile “{n}” saved"), true, tx);
            })),
        )],
    );
    let phones = crate::phone::phones();
    let mut phone_list = col().gap(6.0);
    for p in &phones {
        phone_list = phone_list.child(
            row()
                .gap(10.0)
                .items_center()
                .child(led(if p.online { Some(ok()) } else { None }))
                .child(text(p.name.clone()).font(TextStyle::new(13.5, 500.0)).color(ink()).grow(1.0))
                .child(text(if !p.online { "away".to_string() } else if p.lan { "Wi-Fi".into() } else { "Bluetooth".into() }).font(mono(11.0)).color(faint())),
        );
    }
    let echoconnect = group(
                "g-echoconnect",
        "EchoConnect",
        vec![
            col().w_full()
                .px(4.0)
                .py(6.0)
                .gap(12.0)
                .child(text(format!("Your phone as a microphone and a remote, over the link EchoFiles already keeps with EchoConnect: paired, encrypted, Wi-Fi or Bluetooth. Start a dictation from the phone, or pick Phone under Essentials → Microphone and {} uses its mic.", crate::hypr::pretty(&s.cfg, "dictate"))).font(small()).color(ink3()).wrap())
                .child(row().gap(10.0).items_center().child(led(Some(if crate::phone::bridged() { ok() } else { c("#3A3A40") }))).child(text(if crate::phone::bridged() { "EchoFiles is linked" } else { "Waiting for EchoFiles (it connects on its own when it runs)" }).font(small()).color(ink2())))
                .child(if phones.is_empty() { text("No paired phones yet. Pair EchoConnect from EchoFiles → Phone.").font(small()).color(ink3()) } else { phone_list }),
            toggle("s-bridge", "Allow phones to dictate here", "Off ignores EchoConnect's dictation requests", c2.phone_bridge, |c| c.phone_bridge ^= true),
        ],
    );
    let devices = group(
                "g-devices",
        "Sync and devices",
        vec![
            col().w_full()
                .px(4.0)
                .py(6.0)
                .gap(12.0)
                .child(text("Words, personalities and snippets are shared through a folder you already sync (rclone, Syncthing, EchoFiles), so EchoFlow on your phone uses the same vocabulary.").font(small()).color(ink3()).wrap())
                .child(row().gap(10.0).items_end().child(field("Sync folder", line_input(&s.sync_edit, "sync-dir", "~/Sync/echoscribe", true, |s| &mut s.sync_edit))).child(button("sync-now", "Sync now", |s: &mut Ui, tx| {
                    s.cfg.sync_dir = s.sync_edit.text.trim().to_string();
                    if s.cfg.sync_dir.is_empty() {
                        s.commit();
                        s.toast("Sync is off · give it a folder you already sync to turn it on", true, tx);
                        return;
                    }
                    let added = crate::sync::pull(&mut s.cfg);
                    s.commit();
                    s.toast(if added == 0 { "Synced · already up to date".to_string() } else { format!("Synced · {} from other devices", count(added, "new item", "new items")) }, true, tx);
                }))),
        ],
    );
    let mut macros = col().gap(6.0);
    for m in &c2.macros {
        let phrase = m.phrase.clone();
        macros = macros.child(
            row()
                .gap(10.0)
                .items_center()
                .child(text(format!("“run {}”", m.phrase)).font(mono(12.0)).color(warm()))
                .child(text(m.command.clone()).font(mono(11.5)).color(ink3()).grow(1.0).max_lines(1))
                .child(text(if m.confirm { "asks" } else { "runs" }).font(small()).color(faint()))
                .child(button(&format!("mrm-{}", m.phrase), "Remove", move |s: &mut Ui, _| {
                    let Some(i) = s.cfg.macros.iter().position(|x| x.phrase == phrase) else { return };
                    let gone = s.cfg.macros.remove(i);
                    s.commit();
                    s.toast_undo(format!("Macro “{}” removed", gone.phrase), move |s| {
                        s.cfg.macros.insert(i.min(s.cfg.macros.len()), gone.clone());
                        s.commit();
                    });
                })),
        );
    }
    let automation = group(
                "g-auto",
        "Hooks and macros",
        vec![col().w_full()
            .px(4.0)
            .py(6.0)
            .gap(12.0)
            .child(row().gap(10.0).items_end().child(field("After each dictation, run", line_input(&s.hook_edit, "hook", "~/bin/log-dictation", true, |s| &mut s.hook_edit))).child(button("hook-save", "Save", |s: &mut Ui, tx| {
                s.cfg.post_hook = s.hook_edit.text.trim().to_string();
                s.commit();
                s.toast("Hook saved · text on stdin, details in ECHOSCRIBE_* variables", true, tx);
            })))
            .child(rule())
            .child(text(format!("Macros: say “run <phrase>” to run a command. Ones that ask wait for a {} press.", crate::hypr::pretty(&s.cfg, "dictate"))).font(small()).color(ink3()).wrap())
            .child(macros)
            .child(row().gap(10.0).items_end().flex_wrap().child(field("Phrase", line_input(&s.m_phrase, "m-phrase", "deploy staging", false, |s| &mut s.m_phrase))).child(field("Command", line_input(&s.m_cmd, "m-cmd", "~/bin/deploy staging", true, |s| &mut s.m_cmd))).child(button_primary("m-add", "Add", |s: &mut Ui, tx| {
                let (p, cmd) = (s.m_phrase.text.trim().to_lowercase(), s.m_cmd.text.trim().to_string());
                if p.is_empty() || cmd.is_empty() {
                    s.toast(if p.is_empty() { "Give the macro a phrase to say" } else { "Give the macro a command to run" }, false, tx);
                    return;
                }
                s.cfg.macros.retain(|m| m.phrase != p);
                s.cfg.macros.push(Macro { phrase: p, command: cmd, confirm: true });
                s.m_phrase.clear();
                s.m_cmd.clear();
                s.commit();
            })))],
    );
    let voice_opts = ["anushka", "manisha", "vidya", "arya", "abhilash", "karun"];
    let about = group(
                "g-about",
        "Read aloud and about",
        vec![
            setting("s-tts", "Read-aloud voice", &format!("Sarvam bulbul · {} reads the selection", crate::hypr::pretty(&s.cfg, "speak")), seg("tts", &voice_opts, &c2.tts_voice, |s: &mut Ui, v: &str| {
                s.cfg.tts_voice = v.to_string();
                s.commit();
            })),
            setting("s-ver", concat!("EchoScribe ", env!("CARGO_PKG_VERSION")), "Built with Rune · config in ~/.config/echoscribe", button("open-cfg", "Open folder", |_: &mut Ui, _| {
                let _ = std::process::Command::new("xdg-open").arg(crate::config::config_dir()).spawn();
            })),
            setting("s-adv", "Advanced", "Network log, app log, diagnostics, settings export", button("open-adv", "Open Advanced", |s: &mut Ui, _| super::advanced::open(s))),
            setting("s-quit", "Quit EchoScribe", "Hotkeys stop working until it starts again", danger("quit", "Quit", |_: &mut Ui, tx| tx.quit())),
        ],
    );
    // Five tabs instead of one long wall: each answers one question.
    let (left, right): (Vec<El>, Vec<El>) = match s.settings_tab {
        "Writing" => (vec![text_group, lang], vec![speed, context]),
        "Devices" => (vec![echoconnect, local], vec![devices]),
        "Privacy" => (vec![privacy], vec![spending]),
        "Power" => (vec![automation, profile_group], vec![about]),
        _ => (vec![general], vec![mic]),
    };
    let blurb = match s.settings_tab {
        "Writing" => "How what you say becomes text: punctuation, numbers, code, Hinglish, speed and context.",
        "Devices" => "Your phone as a microphone, the offline model, and sharing words across devices.",
        "Privacy" => "What's kept, what's masked, and what it costs.",
        "Power" => "Hooks, macros, profiles, and the advanced tools.",
        _ => "Start at login, sounds, theme, and which microphone listens.",
    };
    // One column, read top to bottom: every group is a cue on the same line.
    let mut script = col().key(format!("settings-{}", s.settings_tab)).w_full().transition(rune::Transition::opacity());
    for g in left.into_iter().chain(right) {
        script = script.child(g);
    }
    col()
        .gap(32.0)
        .child(head)
        .child(
            col().gap(14.0).items_start().child(stops("settings-tab", &SETTINGS_TABS, s.settings_tab, |s: &mut Ui, v: &str| {
                s.settings_tab = SETTINGS_TABS.iter().copied().find(|t| *t == v).unwrap_or("Essentials");
            })).child(text(blurb).font(small()).color(ink3())),
        )
        .child(script)
}

// ---------------------------------------------------------------- First run

pub fn onboarding(s: &Ui, _cx: &Cx<Ui>) -> El {
    let has_legacy = s.legacy.found && !s.legacy.keys.is_empty();
    // Keys already in the keyring (imported before, or added by hand): nothing to ask for.
    let has_keys = s.keys.values().any(|k| k.masked.is_some());
    let steps = ["Keys", "Microphone", "Practice", "Hotkeys"];
    let mut dots = row().gap(6.0);
    for (i, _) in steps.iter().enumerate() {
        dots = dots.child(el().w(28.0).h(3.0).radius(2.0).fill(if i as u8 <= s.onboard_step { warm() } else { c("#2A2A2F") }).motion(SNAP));
    }
    let next = |label_text: &'static str| button_primary("ob-next", label_text, |s: &mut Ui, _| s.onboard_step += 1);
    let body: El = match s.onboard_step {
        0 => {
            let mut lines = col().gap(6.0);
            for (p, k) in &s.legacy.keys {
                lines = lines.child(
                    row()
                        .h(40.0)
                        .px(16.0)
                        .gap(12.0)
                        .items_center()
                        .radius(10.0)
                        .fill(if s.onboard_done { ok().alpha(0.06) } else { ember().alpha(0.06) })
                        .child(led(Some(if s.onboard_done { ok() } else { ember() })))
                        .child(text(format!("{}_API_KEY", p.to_uppercase())).font(mono(12.5)).color(c("#D6D6DB")).grow(1.0))
                        .child(text(if s.onboard_done { "in keyring".to_string() } else { secrets::mask(k) }).font(mono(12.0)).color(ink3())),
                );
            }
            col()
                .gap(20.0)
                .child(text(if has_legacy && !s.onboard_done { "We found your cloud-dictate setup." } else if has_legacy || has_keys { "Your keys are locked away." } else { "Add a key to start." }).font(display(34.0)).color(ink()))
                .child(text(if has_legacy && !s.onboard_done { "Keys move into the system keyring and are blanked in the old plain-text file. Your settings carry over." } else if has_legacy || has_keys { "They're in the system keyring, unlocked with your login. Next, check the microphone." } else { "EchoScribe needs at least one provider. Deepgram is fastest for English; Sarvam is best for Hindi." }).font(TextStyle::new(14.0, 400.0).lh(22.0)).color(c("#8F8F97")).wrap())
                .child(if has_legacy { sunk().w_full().padding(14.0).gap(6.0).child(lines) } else { el() })
                .child(row().gap(10.0).justify_end().child(button("ob-skip", "Skip setup", |s: &mut Ui, _| {
                    s.onboarding = false;
                    s.cfg.onboarded = true;
                    s.cfg.imported_legacy = true;
                    s.commit();
                })).child(if has_legacy && !s.onboard_done {
                    button_primary("ob-move", "Move keys into the keyring", super::pages::import_legacy)
                } else if has_legacy || has_keys {
                    next("Next: microphone")
                } else {
                    button_primary("ob-providers", "Add a key", |s: &mut Ui, _| {
                        s.onboarding = false;
                        super::go(s, Page::Providers);
                    })
                }))
        }
        1 => {
            let lv = s.levels.last().copied().unwrap_or(0.0);
            let mut vu = row().gap(3.0).h(18.0).w_full();
            for i in 0..40 {
                let lit_on = (i as f32 / 40.0) < lv;
                vu = vu.child(el().grow(1.0).h(18.0).radius(2.0).fill(if lit_on { warm() } else { c("#141416") }));
            }
            col()
                .gap(20.0)
                .child(text("Say something.").font(display(34.0)).color(ink()))
                .child(text("Press Test and talk for four seconds. The bars should move with your voice.").font(TextStyle::new(14.0, 400.0)).color(c("#8F8F97")))
                .child(vu)
                .child(row().gap(10.0).justify_end().child(button("ob-test", "Test", |s: &mut Ui, _| s.send(Cmd::Test(4)))).child(next("It works")))
        }
        2 => col()
            .gap(20.0)
            .child(text("Try it here.").font(display(34.0)).color(ink()))
            .child(text(format!("Click the box, hold {}, say a sentence with an “um” in it, and let go.", crate::hypr::pretty(&s.cfg, "dictate"))).font(TextStyle::new(14.0, 400.0)).color(c("#8F8F97")))
            .child(well().w_full().min_h(110.0).padding(16.0).child(text_input(&s.practice, TextStyle::new(15.0, 400.0).lh(24.0)).key("practice").w_full().color(ink()).placeholder("Your words land here…", faint()).on_edit(|s: &mut Ui| &mut s.practice)))
            .child(row().gap(10.0).justify_end().child(next("Next: hotkeys"))),
        _ => col()
            .gap(18.0)
            .child(text("Your keys.").font(display(34.0)).color(ink()))
            .child(
                col()
                    .gap(10.0)
                    .child(row().gap(12.0).items_center().child(chord(&s.cfg, "dictate", false)).child(text("hold to dictate · double-tap for hands-free").font(small()).color(ink2())))
                    .child(row().gap(12.0).items_center().child(chord(&s.cfg, "command", false)).child(text("hold with text selected to change it").font(small()).color(ink2())))
                    .child(row().gap(12.0).items_center().child(chord(&s.cfg, "palette", false)).child(text("actions palette").font(small()).color(ink2()))),
            )
            .child(text("EchoScribe takes these keys in Hyprland when it starts, from whatever had them. Change any of them on the Hotkeys page.").font(small()).color(ink3()).wrap())
            .child(row().gap(10.0).justify_end().child(button("ob-write", "Claim them now", |s: &mut Ui, tx| {
                let done = crate::hypr::install(&s.cfg);
                s.hotkeys_ok = crate::hypr::installed();
                match done {
                    Ok(_) => s.toast("Shortcuts are EchoScribe's", true, tx),
                    Err(e) => s.toast(e.to_string(), false, tx),
                }
            })).child(button_primary("ob-done", "Done", |s: &mut Ui, _| {
                s.onboarding = false;
                s.cfg.onboarded = true;
                s.commit();
            }))),
    };
    let sheet = panel("onboard").w(660.0).padding(32.0).gap(22.0).modal(true, |s: &mut Ui| s.onboarding = false).child(row().justify_between().items_center().child(label(&format!("Welcome · {} of 4 · {}", s.onboard_step.min(3) + 1, steps[s.onboard_step.min(3) as usize]))).child(dots)).child(body);
    row().key("scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().fill(black(0.55)).backdrop_blur(10.0).transition(rune::Transition::opacity()).child(sheet)
}

// ---------------------------------------------------------------- Home: setup checklist

/// The first days: what's left to make dictation feel like yours. Steps are live (they tick
/// themselves off), clickable, and the card goes away when done or put away.
pub fn setup_card(s: &Ui, _cx: &Cx<Ui>) -> El {
    let key = s.keys.values().any(|k| !matches!(k.state, super::KeyState::Missing | super::KeyState::Bad(_)));
    let (talk, edit) = (crate::hypr::pretty(&s.cfg, "dictate"), crate::hypr::pretty(&s.cfg, "command"));
    // (title, hint, done, where it goes)
    type Step = (&'static str, String, bool, fn(&mut Ui));
    let steps: [Step; 5] = [
        ("Add a provider key", "Deepgram for speed, Sarvam for Hindi".into(), key, |s| super::go(s, Page::Providers)),
        ("Claim the hotkeys", format!("{talk} to talk, {edit} to edit"), s.hotkeys_ok, |s| super::go(s, Page::Hotkeys)),
        ("Dictate once", format!("Hold {talk}, say a sentence, let go"), !s.history.is_empty(), |s| s.send(Cmd::Start { model: None, slot: None })),
        ("Teach it a word", "A name it keeps getting wrong".into(), !s.cfg.words.is_empty(), |s| super::go(s, Page::Cleanup)),
        ("Give each app a voice", "Casual in Slack, formal in Gmail".into(), s.cfg.persona_mode != "auto" || s.history.iter().take(30).any(|e| !e.persona.is_empty() && e.persona != "Clean"), |s| super::go(s, Page::Style)),
    ];
    let done = steps.iter().filter(|x| x.2).count();
    let total = steps.len();
    if s.cfg.setup_dismissed || done == total {
        return el();
    }
    let mut bar = row().gap(4.0).w(160.0);
    for st in &steps {
        bar = bar.child(el().grow(1.0).h(3.0).radius(2.0).fill(if st.2 { warm() } else { white(0.1) }).motion(SNAP));
    }
    let mut list = row().gap(10.0).flex_wrap();
    let next = steps.iter().position(|x| !x.2);
    for (i, (t, d, ok_, go)) in steps.into_iter().enumerate() {
        let is_next = Some(i) == next;
        let mut st = row()
            .key(format!("setup-{i}"))
            .role("button")
            .label(t)
            .w(214.0)
            .padding(14.0)
            .gap(12.0)
            .items_start()
            .radius(14.0)
            .motion(SNAP)
            .press_scale(0.97)
            .on_press(move |s: &mut Ui| go(s))
            .child(
                row()
                    .size(22.0, 22.0)
                    .center()
                    .radius(11.0)
                    .fill(if ok_ { ok().alpha(0.9) } else if is_next { warm() } else { white(0.06) })
                    .child(text(if ok_ { "✓".to_string() } else { (i + 1).to_string() }).font(TextStyle::new(11.5, 700.0)).color(if ok_ || is_next { c("#0B0B0C") } else { ink3() })),
            )
            .child(col().gap(3.0).grow(1.0).min_w(0.0).child(text(t).font(TextStyle::new(13.5, 500.0)).color(if ok_ { ink3() } else { ink() })).child(text(d).font(small()).color(faint()).wrap()));
        st = if is_next { st.fill(warm().alpha(0.06)).border(1.0, warm().alpha(0.25)) } else { st.border(1.0, white(0.06)).hover(white(0.03)) };
        list = list.child(st);
    }
    glass("setup", 0.0)
        .w_full()
        .padding(22.0)
        .gap(16.0)
        .child(
            row()
                .gap(14.0)
                .items_center()
                .child(label(&format!("Make it yours · {done} of {total}")))
                .child(bar)
                .child(el().grow(1.0))
                .child(button("setup-hide", "Put away", |s: &mut Ui, _| {
                    s.cfg.setup_dismissed = true;
                    s.commit();
                })),
        )
        .child(list)
}

// ---------------------------------------------------------------- shortcut sheet

pub fn shortcuts(s: &Ui) -> El {
    // Everything Hyprland runs for us, as set on the Hotkeys page, in two columns; then the
    // keys that only work in this window.
    let anywhere: Vec<(&str, El)> = crate::hypr::ACTS.iter().map(|a| (a.title, chord(&s.cfg, a.id, false))).chain([("Cancel a recording", keycap("Esc", false, false))]).collect();
    let half = anywhere.len().div_ceil(2);
    let mut cols = row().gap(28.0).items_start();
    let mut items = anywhere.into_iter();
    for _ in 0..2 {
        let mut c = col().grow(1.0).w(0.0).min_w(0.0).gap(2.0);
        for (what, keys) in items.by_ref().take(half) {
            c = c.child(row().h(36.0).gap(12.0).items_center().child(text(what).font(small()).color(ink2()).grow(1.0).min_w(0.0).max_lines(1)).child(keys));
        }
        cols = cols.child(c);
    }
    let mut here = row().gap(22.0).flex_wrap().items_center();
    for (what, keys) in [("Find anything", &["Ctrl", "K"][..]), ("Pages", &["Ctrl", "1 – 0"]), ("Settings", &["Ctrl", ","]), ("This sheet", &["?"])] {
        let mut r = row().gap(4.0).items_center().child(text(what).font(small()).color(ink3()).mr(6.0));
        for k in keys {
            r = r.child(keycap(k, false, false));
        }
        here = here.child(r);
    }
    let grid = col().gap(18.0).child(label("Anywhere")).child(cols).child(rule()).child(label("In this window")).child(here);
    let sheet = col()
        .key("shortcuts")
        .w(820.0)
        .padding(26.0)
        .gap(16.0)
        .radius(22.0)
        .fill(c("#141416").alpha(0.97))
        .border(1.0, white(0.09))
        .shadow(30.0, 80.0, black(0.8))
        .modal(true, |s: &mut Ui| s.shortcuts_open = false)
        .child(row().justify_between().items_center().child(text("Shortcuts").font(display(28.0)).color(ink())).child(row().gap(14.0).items_center().child(button("sheet-edit", "Change them", |s: &mut Ui, _| {
            s.shortcuts_open = false;
            super::go(s, Page::Hotkeys);
        })).child(text("esc closes").font(mono(11.0)).color(faint()))))
        .child(grid);
    row().key("shortcuts-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().fill(black(0.55)).backdrop_blur(8.0).transition(rune::Transition::opacity()).on_press(|s: &mut Ui| s.shortcuts_open = false).child(sheet)
}
