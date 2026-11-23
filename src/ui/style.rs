//! The Style page: where words go and how they sound. Four tabs:
//! - Apps: what each app gets (personality, how text goes in, line breaks, send).
//! - Personalities: voices for the cleanup step, with a live "try it".
//! - Actions: command mode (Right Alt) and one-press transforms of the selection.
//! - Snippets: say a trigger, get exact text.

use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text, text_input};

use super::kit::*;
use super::Ui;
use crate::config::{Action, AppRule, Personality, Snippet, Template};
use crate::engine::Cmd;
use crate::providers;

pub const TABS: [&str; 4] = ["Apps", "Personalities", "Actions", "Snippets"];
const GROUPS: [&str; 7] = ["Chat", "Email", "Code", "Terminal", "Notes", "Docs", "Other"];
const SAMPLE: &str = "um so I think we should uh move the review to thursday, no wait friday, does that work for you";

fn panel(s: &Ui, key: &str) -> El {
    let _ = s;
    glass(key, 0.0)
}

fn slug(name: &str) -> String {
    let base: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let base = base.trim_matches('-').to_string();
    format!("{}-{}", if base.is_empty() { "item".into() } else { base }, crate::history::now() % 100_000)
}

/// A small selectable pill.
fn pill<S: 'static>(key: String, label_text: &str, on: bool, f: impl Fn(&mut S) + 'static) -> El {
    let mut p = row()
        .key(key)
        .role("radio")
        .label(label_text)
        .checked(on)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(9.0)
        .motion(SNAP)
        .press_scale(0.96)
        .on_press(f)
        .child(text(label_text).font(TextStyle::new(12.5, 500.0)).color(if on { c("#0B0B0C") } else { ink2() }));
    p = if on { p.fill(c("#E4E6EA")).gradient(Color::WHITE, c("#CFD1D6")).shadow(3.0, 10.0, black(0.6)) } else { p.border(1.0, white(0.09)).hover(white(0.05)) };
    p
}

/// A static mono tag.
fn tag(t: &str, lit: bool) -> El {
    row()
        .h(22.0)
        .px(8.0)
        .center()
        .radius(6.0)
        .fill(if lit { warm().alpha(0.1) } else { white(0.04) })
        .border(1.0, if lit { warm().alpha(0.25) } else { white(0.07) })
        .child(text(t.to_string()).font(mono(10.5)).color(if lit { warm() } else { ink2() }))
}

fn field(label_text: &str, input: El) -> El {
    col().gap(8.0).grow(1.0).min_w(0.0).child(text(label_text).font(small()).color(c("#8F8F97"))).child(well().h(42.0).px(14.0).center_y().child(input))
}

fn area(label_text: &str, input: El, h: f32) -> El {
    col().gap(8.0).w_full().child(text(label_text).font(small()).color(c("#8F8F97"))).child(well().w_full().min_h(h).padding(14.0).child(input))
}

fn input(edit: &rune::TextEdit, key: &str, ph: &str, mono_font: bool, access: fn(&mut Ui) -> &mut rune::TextEdit) -> El {
    text_input(edit, if mono_font { mono(13.0) } else { TextStyle::new(14.0, 400.0) }).key(key.to_string()).w_full().single_line().color(ink()).placeholder(ph, faint()).on_edit(access)
}

fn multi(edit: &rune::TextEdit, key: &str, ph: &str, access: fn(&mut Ui) -> &mut rune::TextEdit) -> El {
    text_input(edit, TextStyle::new(13.5, 400.0).lh(21.0)).key(key.to_string()).w_full().color(ink()).placeholder(ph, faint()).on_edit(access)
}

pub fn page(s: &Ui, cx: &Cx<Ui>) -> El {
    let pinned = s.cfg.persona_mode != "auto";
    let now = if pinned { format!("Pinned everywhere: {}", s.cfg.persona(&s.cfg.persona_mode).name) } else { "Each app uses its own personality".to_string() };
    let head = row()
        .gap(16.0)
        .items_end()
        .justify_between()
        .flex_wrap()
        .child(super::pages::title("05 · Style", "Sound like you, everywhere.", "Personalities shape the words. App rules decide which one each app gets and how the text goes in."))
        .child(col().gap(10.0).items_end().child(row().gap(8.0).items_center().child(led(Some(if pinned { warm() } else { ok() }))).child(text(now).font(small()).color(ink2()))).child(stops("style-tab", &TABS, s.style_tab, |s: &mut Ui, v: &str| {
            s.style_tab = TABS.iter().find(|t| **t == v).copied().unwrap_or("Apps");
            if s.style_tab == "Apps" {
                s.last_app = crate::engine::read_last_app();
            }
        })));
    let body = match s.style_tab {
        "Personalities" => personalities(s, cx),
        "Actions" => actions(s, cx),
        "Snippets" => snippets(s, cx),
        _ => apps(s, cx),
    };
    col().gap(36.0).child(head).child(body)
}

// ---------------------------------------------------------------- Apps

pub fn select_rule(s: &mut Ui, id: &str) {
    s.sel_rule = id.to_string();
    let r = rule_ref(s, id).cloned().unwrap_or_default();
    s.f_name.replace_text(r.name);
    s.f_class.replace_text(r.class);
    s.f_title.replace_text(r.title);
    s.f_words.replace_text(r.words.join(", "));
}

fn rule_ref<'a>(s: &'a Ui, id: &str) -> Option<&'a AppRule> {
    if id == "default" { Some(&s.cfg.default_rule) } else { s.cfg.rules.iter().find(|r| r.id == id) }
}

fn with_rule(s: &mut Ui, f: impl FnOnce(&mut AppRule)) {
    let id = s.sel_rule.clone();
    let r = if id == "default" { Some(&mut s.cfg.default_rule) } else { s.cfg.rules.iter_mut().find(|r| r.id == id) };
    if let Some(r) = r {
        f(r);
        s.commit();
    }
}

fn save_rule(s: &mut Ui, tx: &mut Tx) {
    let (n, c, t) = (s.f_name.text.trim().to_string(), s.f_class.text.trim().to_string(), s.f_title.text.trim().to_string());
    let words: Vec<String> = s.f_words.text.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
    let default = s.sel_rule == "default";
    with_rule(s, |r| {
        r.words = words;
        if !n.is_empty() {
            r.name = n;
        }
        if !default {
            r.class = c;
            r.title = t;
        }
    });
    s.toast("Rule saved", true, tx);
}

/// An app as a chip: its logo, its name, and the voice it gets.
fn rule_row(s: &Ui, r: &AppRule) -> El {
    let on = s.sel_rule == r.id;
    let persona = if r.personality.is_empty() { "Default".to_string() } else { s.cfg.persona(&r.personality).name };
    let id = r.id.clone();
    let query = r.class.split('|').next().unwrap_or("").to_string();
    let k = format!("rule-{}", r.id);
    let k2 = k.clone();
    let mut chip = row()
        .key(k.clone())
        .role("button")
        .label(r.name.clone())
        .grow(1.0)
        .min_w(210.0)
        .max_w(320.0)
        .h(56.0)
        .pl(10.0)
        .pr(14.0)
        .gap(12.0)
        .items_center()
        .radius(18.0)
        .motion(SNAP)
        .press_scale(0.96)
        .on_press(move |s: &mut Ui| {
            super::fx::touch(&k2);
            select_rule(s, &id)
        })
        .child(badge(&r.name, &query, 36.0))
        .child(col().grow(1.0).min_w(0.0).gap(1.0).child(text(r.name.clone()).font(TextStyle::new(13.5, 600.0)).color(if on { ink() } else { ink2() }).max_lines(1)).child(text(format!("{persona} · {}", r.output)).font(small()).color(ink3()).max_lines(1)));
    if r.auto_send {
        chip = chip.child(led(Some(ember())));
    }
    chip = if on { chip.fill(white(0.075)).border_gradient(1.0, ember().alpha(0.6), white(0.05)) } else { chip.fill(white(0.02)).border(1.0, white(0.05)).hover(white(0.04)) };
    if super::fx::touched(&k) {
        chip = chip.child(fx_layer(super::fx::TOUCH, [super::fx::EMBER, 0.0, 0.0, 0.0]).radius(18.0));
    }
    chip
}

/// A sentence in a personality's voice, so you can hear it before you pick it.
pub fn sample(p: &Personality) -> String {
    if let Some((_, out)) = p.examples.first().filter(|e| !e.1.trim().is_empty()) {
        return out.clone();
    }
    let mut t = if p.language == "Hinglish" {
        "Hey, deck Friday se pehle bhej dena, review ke liye chahiye.".to_string()
    } else if p.length == "Tighten" {
        match p.formality {
            0 | 1 => "hey send me the deck before friday".to_string(),
            2 => "Send me the deck before Friday for the review.".to_string(),
            _ => "Please send me the deck before Friday for the review.".to_string(),
        }
    } else {
        match p.formality {
            0 | 1 => "hey can you send me the deck before friday, need it for the review".to_string(),
            2 => "Hey, can you send me the deck before Friday? I need it for the review.".to_string(),
            _ => "Could you please send me the deck before Friday? I need it for the review.".to_string(),
        }
    };
    if p.caps.eq_ignore_ascii_case("lowercase") {
        t = t.to_lowercase();
    }
    if p.emoji {
        t.push_str(" :)");
    }
    t
}

fn apps(s: &Ui, _cx: &Cx<Ui>) -> El {
    let app = &s.last_app;
    let matched_rule = s.cfg.rule_for(&app.class, &app.title);
    let persona = s.cfg.persona_for(&matched_rule);
    let label_txt = app.label();
    let letters: String = label_txt.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
    let has_app = !app.class.is_empty();
    let matched = matched_rule.id != "default";
    let (class_c, title_c) = (app.class.clone(), app.title.clone());
    let _ = letters;
    // The stage: the app you were just in, its real logo, and how you sound there.
    let voice_line = sample(&persona);
    let caret = el().w(2.0).h(26.0).radius(1.0).fill(ember()).shadow(0.0, 12.0, ember().alpha(0.8)).mb(5.0).looping(rune::LoopSpec::opacity(1.1, 0.0, 0.15, 1.0));
    let now = stage_card("now", violet(), super::fx::VIOLET).child(
        row()
            .w_full()
            .padding(28.0)
            .gap(28.0)
            .items_center()
            .flex_wrap()
            .child(
                col()
                    .w(220.0)
                    .gap(14.0)
                    .child(badge(&label_txt, &app.class, 84.0))
                    .child(col().gap(3.0).child(label("Last app you spoke into")).child(text(if has_app { label_txt.clone() } else { "Nothing yet".into() }).font(display(24.0)).color(ink())).child(text(if !has_app { "Dictate once and it shows up here.".into() } else if app.class.eq_ignore_ascii_case(&label_txt) { String::new() } else { app.class.clone() }).font(mono(11.0)).color(ink3()).max_lines(1))),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(320.0)
                    .gap(14.0)
                    .child(row().gap(8.0).items_center().child(led(Some(violet()))).child(label(&format!("There you sound like · {}", persona.name))))
                    .child(row().items_end().gap(6.0).child(text(format!("“{voice_line}”")).font(TextStyle::new(24.0, 450.0).tracking(-0.4).lh(35.0)).color(ink()).wrap().grow(1.0).min_w(0.0)).child(caret))
                    .child(
                        row()
                            .gap(6.0)
                            .flex_wrap()
                            .items_center()
                            .child(tag(&format!("→ {}", matched_rule.name), matched))
                            .child(tag(&matched_rule.output, false))
                            .child(tag(&matched_rule.newline, false))
                            .child(el().grow(1.0))
                            .child(if matched {
                                let id = matched_rule.id.clone();
                                button("now-edit", "Edit its rule", move |s: &mut Ui, _| select_rule(s, &id))
                            } else {
                                button_primary("now-make", "Make a rule for this app", move |s: &mut Ui, tx| {
                                    let name = if has_app { crate::context::App { class: class_c.clone(), title: title_c.clone() }.label() } else { "New app".into() };
                                    let r = AppRule { id: slug(&name), name: name.clone(), class: class_c.to_lowercase(), ..AppRule::default() };
                                    let id = r.id.clone();
                                    s.cfg.rules.insert(0, r);
                                    s.commit();
                                    select_rule(s, &id);
                                    s.toast(format!("Rule for {name} created"), true, tx);
                                })
                            }),
                    ),
            ),
    );

    let mut list = row().key("rules").w_full().flex_wrap().gap(8.0);
    for r in &s.cfg.rules {
        list = list.child(rule_row(s, r));
    }
    list = list.child(rule_row(s, &s.cfg.default_rule)).child(
        row().key("rule-new").role("button").label("New rule").h(56.0).px(18.0).gap(10.0).items_center().radius(18.0).border(1.0, white(0.16)).border_dash(4.0, 4.0).hover(white(0.04)).press_scale(0.96).on_press(|s: &mut Ui| {
            let r = AppRule { id: slug("rule"), ..AppRule::default() };
            let id = r.id.clone();
            s.cfg.rules.push(r);
            s.commit();
            select_rule(s, &id);
        }).child(text("+").font(TextStyle::new(16.0, 500.0)).color(ink2())).child(text("New rule").font(TextStyle::new(13.5, 600.0)).color(ink2())),
    );

    let editor = match rule_ref(s, &s.sel_rule) {
        None => col().key("rule-editor").w_full().child(text("Pick a rule to edit, or make one for the app you're in.").font(body()).color(ink3())),
        Some(r) => {
            let default = r.id == "default";
            let mut personas = row().gap(8.0).flex_wrap().child(pill("rp-default".into(), "Default", r.personality.is_empty(), |s: &mut Ui| with_rule(s, |r| r.personality.clear())));
            for p in &s.cfg.personalities {
                let pid = p.id.clone();
                personas = personas.child(pill(format!("rp-{}", p.id), &p.name, r.personality == p.id, move |s: &mut Ui| {
                    let pid = pid.clone();
                    with_rule(s, move |r| r.personality = pid);
                }));
            }
            let how = match r.output.as_str() {
                "Paste" => "Pasted with Ctrl+V. Fast and exact; your clipboard comes back after.",
                "Rich" => "Pasted as rich text: lists and bold become real formatting (Gmail, Docs).",
                "Terminal" => "Pasted with Ctrl+Shift+V, the way terminals expect.",
                _ => "Typed key by key. Works almost everywhere.",
            };
            let nl = if r.newline == "Shift+Enter" { "Line breaks press Shift+Enter, so chat apps don't send early." } else { "Line breaks press Enter." };
            let mut ed = col().key("rule-editor").w_full().gap(24.0);
            ed = ed.child(row().gap(14.0).items_end().flex_wrap().child(field("Name", input(&s.f_name, "f-name", "Slack", false, |s| &mut s.f_name).on_submit(save_rule))).child(seg("rule-group", &GROUPS, &r.group, |s: &mut Ui, v: &str| {
                let v = v.to_string();
                with_rule(s, move |r| r.group = v);
            })));
            if !default {
                ed = ed.child(col().gap(10.0).child(label("Match")).child(
                    row()
                        .gap(14.0)
                        .flex_wrap()
                        .child(field("App class contains", input(&s.f_class, "f-class", "slack|discord", true, |s| &mut s.f_class).on_submit(save_rule)))
                        .child(field("Window title contains", input(&s.f_title, "f-title", "gmail", true, |s| &mut s.f_title).on_submit(save_rule))),
                ).child(text("Separate alternatives with |. Both must match when both are set. The first matching rule wins.").font(small()).color(ink3())));
            }
            ed = ed
                .child(col().gap(10.0).child(label("Voice")).child(personas))
                .child(col().gap(10.0).child(label("Put text in by")).child(seg("rule-out", &["Type", "Paste", "Rich", "Terminal"], &r.output, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_rule(s, move |r| r.output = v);
                })).child(text(how).font(small()).color(ink3())))
                .child(col().gap(10.0).child(label("New line")).child(seg("rule-nl", &["Enter", "Shift+Enter"], &r.newline, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_rule(s, move |r| r.newline = v);
                })).child(text(nl).font(small()).color(ink3())))
                .child(
                    row()
                        .w_full()
                        .flex_wrap()
                        .gap(6.0)
                        .items_stretch()
                        .child(line("r-md", "Markdown", "Lists, bold and code formatting where it helps", r.markdown, |s: &mut Ui| with_rule(s, |r| r.markdown ^= true)))
                        .child(line("r-send", "Say “send it” to send", "Ends with “send it” → presses Enter after typing", r.auto_send, |s: &mut Ui| with_rule(s, |r| r.auto_send ^= true)))
                        .child(line("r-clean", "Clean up", "Off types exactly what was heard", r.cleanup, |s: &mut Ui| with_rule(s, |r| r.cleanup ^= true)))
                        .child(line("r-local", "Keep it on this machine", "Uses the local model and skips cloud cleanup here (password managers, work chats)", r.local_only, |s: &mut Ui| with_rule(s, |r| r.local_only ^= true))),
                )
                .child(field("Words for this app", input(&s.f_words, "f-words", "Kubernetes, Ravindra, PR-1123", false, |s| &mut s.f_words).on_submit(save_rule)));
            let mut foot = row().gap(10.0).justify_end();
            if !default {
                foot = foot.child(danger("rule-del", "Delete rule", |s: &mut Ui, _| {
                    let id = s.sel_rule.clone();
                    let Some(i) = s.cfg.rules.iter().position(|r| r.id == id) else { return };
                    let gone = s.cfg.rules.remove(i);
                    s.commit();
                    s.sel_rule.clear();
                    s.toast_undo(format!("Rule “{}” deleted", gone.name), move |s| {
                        s.cfg.rules.insert(i.min(s.cfg.rules.len()), gone.clone());
                        s.commit();
                        select_rule(s, &gone.id);
                    });
                }));
            }
            ed.child(foot.child(button_primary("rule-save", "Save", save_rule)))
        }
    };
    let rule_name = { let n = rule_ref(s, &s.sel_rule).map(|r| r.name.clone()).unwrap_or_default(); if n.is_empty() { "Its rule".to_string() } else { format!("Rule · {n}") } };
    col().w_full().gap(36.0).child(now).child(col().w_full().child(cue("Apps", list)).child(cue(&rule_name, editor)))
}

// ---------------------------------------------------------------- Personalities

pub fn select_persona(s: &mut Ui, id: &str) {
    s.sel_persona = id.to_string();
    s.persona_try = None;
    let p = s.cfg.personalities.iter().find(|p| p.id == id).cloned().unwrap_or_default();
    s.p_name.replace_text(p.name);
    s.p_prompt.replace_text(p.prompt);
    s.p_raw.clear();
    s.p_out.clear();
}

fn with_persona(s: &mut Ui, f: impl FnOnce(&mut Personality)) {
    let id = s.sel_persona.clone();
    if let Some(p) = s.cfg.personalities.iter_mut().find(|p| p.id == id) {
        f(p);
        s.commit();
    }
}

fn save_persona(s: &mut Ui, tx: &mut Tx) {
    let (n, pr) = (s.p_name.text.trim().to_string(), s.p_prompt.text.trim().to_string());
    with_persona(s, |p| {
        if !n.is_empty() {
            p.name = n;
        }
        p.prompt = pr;
    });
    s.toast("Personality saved", true, tx);
}

fn traits(p: &Personality) -> String {
    let tone = ["very casual", "casual", "neutral", "polished", "very formal"][p.formality.min(4) as usize];
    let mut t = vec![tone.to_string()];
    if p.length == "Tighten" {
        t.push("tight".into());
    }
    if p.caps == "lowercase" {
        t.push("lowercase".into());
    }
    if p.emoji {
        t.push("emoji".into());
    }
    if p.language != "As spoken" {
        t.push(p.language.to_lowercase());
    }
    t.join(" · ")
}

fn personalities(s: &Ui, _cx: &Cx<Ui>) -> El {
    let mut deck = row().key("deck").gap(16.0).flex_wrap().pt(10.0);
    for p in &s.cfg.personalities {
        let editing = s.sel_persona == p.id;
        let everywhere = s.cfg.persona_mode == p.id;
        let used_by = s.cfg.rules.iter().filter(|r| r.personality == p.id).count() + usize::from(s.cfg.default_persona == p.id);
        let key = format!("pc-{}", p.id);
        let base = if editing { panel(s, &key).border(1.0, warm().alpha(0.3)).offset(0.0, -8.0) } else { sunk().key(key.clone()).radius(20.0) };
        let sample = p.examples.first().map(|e| e.1.clone()).unwrap_or_else(|| p.prompt.clone());
        let id = p.id.clone();
        deck = deck.child(
            base.w(224.0)
                .h(196.0)
                .padding(18.0)
                .gap(10.0)
                .role("button")
                .label(p.name.clone())
                .motion(MORPH)
                .press_scale(0.97)
                .on_press(move |s: &mut Ui| select_persona(s, &id))
                .child(row().justify_between().items_center().child(text(if everywhere { "EVERYWHERE".into() } else { count(used_by, "app", "apps").to_uppercase() }).font(TextStyle::new(10.0, 500.0).mono().tracking(1.2)).color(if everywhere { warm() } else { faint() })).child(led(if everywhere { Some(warm()) } else if editing { Some(ok()) } else { None })))
                .child(text(p.name.clone()).font(TextStyle::new(19.0, 400.0).tracking(-0.4)).color(if editing { ink() } else { ink2() }))
                .child(text(format!("“{}”", sample.chars().take(90).collect::<String>())).font(TextStyle::new(12.5, 400.0).lh(19.0)).color(ink3()).wrap().max_lines(3).grow(1.0))
                .child(text(traits(p)).font(mono(10.5)).color(faint()).max_lines(1)),
        );
    }
    deck = deck.child(
        sunk()
            .key("pc-new")
            .w(224.0)
            .h(196.0)
            .center()
            .gap(8.0)
            .border(1.0, white(0.08))
            .role("button")
            .label("New personality")
            .hover(white(0.02))
            .on_press(|s: &mut Ui| {
                let p = Personality { id: slug("voice"), name: "New voice".into(), ..Personality::default() };
                let id = p.id.clone();
                s.cfg.personalities.push(p);
                s.commit();
                select_persona(s, &id);
            })
            .child(text("+").font(display(40.0)).color(ink3()))
            .child(text("New personality").font(small()).color(ink3())),
    );

    let mode = row().gap(14.0).items_center().flex_wrap().child(label("Voice in use")).child(seg(
        "persona-mode",
        &["Follow each app", "One everywhere"],
        if s.cfg.persona_mode == "auto" { "Follow each app" } else { "One everywhere" },
        |s: &mut Ui, v: &str| {
            s.cfg.persona_mode = if v == "Follow each app" { "auto".into() } else if s.sel_persona.is_empty() { s.cfg.default_persona.clone() } else { s.sel_persona.clone() };
            s.commit();
        },
    )).child(text(format!("{} cycles through them from anywhere.", crate::hypr::pretty(&s.cfg, "persona"))).font(small()).color(ink3()));

    let editor = match s.cfg.personalities.iter().find(|p| p.id == s.sel_persona) {
        None => panel(s, "p-editor").w_full().padding(28.0).child(text("Pick a personality to tune it, or make a new one.").font(body()).color(ink3())),
        Some(p) => {
            let f = p.formality;
            let left = col()
                .grow(1.0)
                .min_w(340.0)
                .gap(22.0)
                .child(field("Name", input(&s.p_name, "p-name", "Casual chat", false, |s| &mut s.p_name).on_submit(save_persona)))
                .child(col().gap(12.0).child(row().justify_between().child(label("Formality")).child(text(["Very casual", "Casual", "Neutral", "Polished", "Very formal"][f.min(4) as usize]).font(mono(12.0)).color(ink()))).child(slider("p-formal", f as f32 / 4.0, 320.0, |s: &mut Ui, t| {
                    let v = (t * 4.0).round() as u8;
                    with_persona(s, move |p| {
                        if p.formality != v {
                            p.formality = v;
                        }
                    });
                })))
                .child(row().gap(18.0).flex_wrap().child(col().gap(10.0).child(label("Length")).child(seg("p-len", &["Keep", "Tighten"], &p.length, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_persona(s, move |p| p.length = v);
                }))).child(col().gap(10.0).child(label("Capitals")).child(seg("p-caps", &["Normal", "lowercase"], &p.caps, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_persona(s, move |p| p.caps = v);
                }))))
                .child(col().gap(10.0).child(label("Language")).child(seg("p-lang", &["As spoken", "English", "Hinglish"], &p.language, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_persona(s, move |p| p.language = v);
                })))
                .child(sunk().w_full().child(setting("p-emoji", "Emoji", "At most one, where a person would add one", switch("sw-p-emoji", p.emoji, "Emoji", |s: &mut Ui| with_persona(s, |p| p.emoji ^= true)))));

            let mut examples = col().gap(8.0);
            for (i, (raw, out)) in p.examples.iter().enumerate() {
                examples = examples.child(
                    row()
                        .key(format!("ex-{i}"))
                        .gap(12.0)
                        .items_start()
                        .padding(12.0)
                        .radius(12.0)
                        .fill(white(0.025))
                        .child(text(raw.clone()).font(TextStyle::new(12.5, 400.0).lh(19.0)).color(ink3()).wrap().grow(1.0).min_w(0.0))
                        .child(text("→").font(body()).color(faint()))
                        .child(text(out.clone()).font(TextStyle::new(12.5, 400.0).lh(19.0)).color(ink()).wrap().grow(1.0).min_w(0.0))
                        .child(row().key(format!("ex-rm-{i}")).role("button").label("Remove example").size(22.0, 22.0).center().radius(6.0).hover(white(0.08)).on_press(move |s: &mut Ui| with_persona(s, move |p| {
                            if i < p.examples.len() {
                                p.examples.remove(i);
                            }
                        })).child(text("×").font(TextStyle::new(14.0, 400.0)).color(ink3()))),
                );
            }
            let add_example = row()
                .gap(10.0)
                .items_end()
                .flex_wrap()
                .child(field("Said", input(&s.p_raw, "p-raw", "yeah so lets push it", false, |s| &mut s.p_raw)))
                .child(field("Should come out as", input(&s.p_out, "p-out", "Let's push it.", false, |s| &mut s.p_out)))
                .child(button("p-ex-add", "Add example", |s: &mut Ui, tx| {
                    let (a, b) = (s.p_raw.text.trim().to_string(), s.p_out.text.trim().to_string());
                    if a.is_empty() || b.is_empty() {
                        s.toast("An example needs both what you said and how it should come out", false, tx);
                        return;
                    }
                    s.p_raw.clear();
                    s.p_out.clear();
                    with_persona(s, move |p| p.examples.push((a, b)));
                }));
            let try_box = match &s.persona_try {
                None => col().gap(6.0).child(text(format!("“{SAMPLE}”")).font(TextStyle::new(12.5, 400.0).lh(19.0)).color(ink3()).wrap()).child(button("p-try", "Try it on this sentence", |s: &mut Ui, _| try_persona(s))),
                Some(Ok(t)) => col().gap(6.0).child(text(format!("“{SAMPLE}”")).font(TextStyle::new(12.0, 400.0).lh(18.0)).color(faint()).wrap()).child(text(t.clone()).font(TextStyle::new(15.0, 400.0).lh(23.0)).color(ink()).wrap()).child(button("p-try", "Try again", |s: &mut Ui, _| try_persona(s))),
                Some(Err(e)) => col().gap(6.0).child(text(e.clone()).font(small()).color(c("#FF9A9A")).wrap()).child(button("p-try", "Try again", |s: &mut Ui, _| try_persona(s))),
            };
            let right = col()
                .grow(1.2)
                .min_w(380.0)
                .gap(22.0)
                .child(area("Instructions", multi(&s.p_prompt, "p-prompt", "Relaxed chat between colleagues. Short sentences.", |s| &mut s.p_prompt), 92.0))
                .child(col().gap(10.0).child(label(&format!("Examples · {}", p.examples.len()))).child(examples).child(add_example))
                .child(sunk().w_full().padding(16.0).gap(10.0).child(label("Sounds like")).child(try_box));
            let count = s.cfg.personalities.len();
            let pid = p.id.clone();
            panel(s, "p-editor")
                .w_full()
                .padding(28.0)
                .gap(24.0)
                .child(row().gap(36.0).items_start().flex_wrap().child(left).child(right))
                .child(
                    row()
                        .gap(10.0)
                        .justify_end()
                        .child(button("p-default", if s.cfg.default_persona == pid { "Default for new apps ✓" } else { "Make default" }, move |s: &mut Ui, _| {
                            s.cfg.default_persona = s.sel_persona.clone();
                            s.commit();
                        }))
                        .child(button("p-dup", "Duplicate", |s: &mut Ui, _| {
                            if let Some(mut p) = s.cfg.personalities.iter().find(|p| p.id == s.sel_persona).cloned() {
                                p.id = slug(&p.name);
                                p.name = format!("{} copy", p.name);
                                let id = p.id.clone();
                                s.cfg.personalities.push(p);
                                s.commit();
                                select_persona(s, &id);
                            }
                        }))
                        .child(if count > 1 {
                            danger("p-del", "Delete", |s: &mut Ui, tx| {
                                let id = s.sel_persona.clone();
                                s.cfg.personalities.retain(|p| p.id != id);
                                for r in s.cfg.rules.iter_mut().filter(|r| r.personality == id) {
                                    r.personality.clear();
                                }
                                if s.cfg.persona_mode == id {
                                    s.cfg.persona_mode = "auto".into();
                                }
                                s.commit();
                                s.sel_persona.clear();
                                s.toast("Personality deleted", true, tx);
                            })
                        } else {
                            el()
                        })
                        .child(button_primary("p-save", "Save", save_persona)),
                )
        }
    };
    col().gap(28.0).child(mode).child(deck).child(editor)
}

fn try_persona(s: &mut Ui) {
    let Some(p) = s.cfg.personalities.iter().find(|p| p.id == s.sel_persona).cloned() else { return };
    let cfg = s.cfg.clone();
    s.persona_try = Some(Ok("…".into()));
    s.background(
        move || {
            let rule = AppRule { name: "Preview".into(), ..AppRule::default() };
            let mut c = cfg.clone();
            if c.cleanup.engine == "off" {
                c.cleanup.engine = providers::assistant_model(&cfg).unwrap_or_default();
            }
            providers::cleanup(&c, SAMPLE, "en", &p, &rule, "", None)
        },
        |s, r| s.persona_try = Some(r),
    );
}

// ---------------------------------------------------------------- Actions

pub fn select_action(s: &mut Ui, id: &str) {
    s.sel_action = id.to_string();
    let a = s.cfg.actions.iter().find(|a| a.id == id).cloned().unwrap_or_default();
    s.a_name.replace_text(a.name);
    s.a_prompt.replace_text(a.prompt);
}

fn with_action(s: &mut Ui, f: impl FnOnce(&mut Action)) {
    let id = s.sel_action.clone();
    if let Some(a) = s.cfg.actions.iter_mut().find(|a| a.id == id) {
        f(a);
        s.commit();
    }
}

fn save_action(s: &mut Ui, tx: &mut Tx) {
    let (n, p) = (s.a_name.text.trim().to_string(), s.a_prompt.text.trim().to_string());
    with_action(s, |a| {
        if !n.is_empty() {
            a.name = n;
        }
        a.prompt = p;
    });
    s.toast("Action saved", true, tx);
}

const ASSISTANTS: [(&str, &str); 4] = [
    ("sarvam/sarvam-105b-conversations", "Sarvam 105B"),
    ("groq/llama-3.3-70b-versatile", "Llama 70B · Groq"),
    ("openrouter/anthropic/claude-haiku-4.5", "Claude Haiku"),
    ("openrouter/google/gemini-2.5-flash", "Gemini Flash"),
];

fn actions(s: &Ui, _cx: &Cx<Ui>) -> El {
    let edit = crate::hypr::pretty(&s.cfg, "command");
    let step = |n: &str, t: &str, d: &str| col().gap(6.0).w(0.0).grow(1.0).min_w(110.0).child(text(n.to_string()).font(mono(11.0)).color(warm())).child(text(t.to_string()).font(TextStyle::new(15.0, 500.0)).color(ink())).child(text(d.to_string()).font(small()).color(ink3()).wrap());
    let mut assist = row().gap(8.0).flex_wrap();
    for (id, name) in ASSISTANTS {
        let has = crate::secrets::has(providers::provider_of(id));
        assist = assist.child(pill(format!("as-{name}"), name, s.cfg.assistant == id, move |s: &mut Ui| {
            s.cfg.assistant = id.to_string();
            s.commit();
        }).opacity(if has { 1.0 } else { 0.45 }));
    }
    let hero = panel(s, "cmd-hero")
        .w_full()
        .padding(28.0)
        .gap(26.0)
        .child(
            row()
                .gap(28.0)
                .items_center()
                .flex_wrap()
                .child(keycap(&crate::hypr::pretty(&s.cfg, "command"), false, true).h(64.0).px(28.0))
                .child(col().grow(1.0).min_w(320.0).gap(6.0).child(text("Command mode").font(display(30.0)).color(ink())).child(text(format!("Select text anywhere, hold {edit}, and say what to change. The selection is replaced in the app's personality.")).font(TextStyle::new(14.0, 400.0).lh(22.0)).color(c("#8F8F97")).wrap())),
        )
        .child(row().gap(20.0).flex_wrap().child(step("01", "Select", "Any text, any app")).child(step("02", &format!("Hold {edit}"), "The overlay shows how many words")).child(step("03", "Say it", "“make this more formal”, “translate to Hindi”")).child(step("04", "Replaced", "Typed over your selection")))
        .child(rule())
        .child(setting("cmd-write", "Write when nothing is selected", &format!("Hold {edit} with no selection and say what to write: “a polite reply saying I'll be late”. The overlay says Write."), switch("sw-write", s.cfg.write_mode, "Write mode", |s: &mut Ui| {
            s.cfg.write_mode ^= true;
            s.commit();
        })).px(0.0))
        .child(col().gap(10.0).child(label("Model for commands and actions")).child(assist));

    let mut tiles = row().key("tiles").gap(16.0).flex_wrap();
    for a in &s.cfg.actions {
        let on = s.sel_action == a.id;
        let key = format!("at-{}", a.id);
        let base = if on { panel(s, &key).border(1.0, warm().alpha(0.3)) } else { sunk().key(key.clone()).radius(18.0).hover(white(0.02)) };
        let id = a.id.clone();
        tiles = tiles.child(
            base.w(256.0)
                .h(132.0)
                .padding(16.0)
                .gap(8.0)
                .role("button")
                .label(a.name.clone())
                .motion(SNAP)
                .press_scale(0.97)
                .on_press(move |s: &mut Ui| select_action(s, &id))
                .child(row().justify_between().items_center().child(text(a.name.clone()).font(TextStyle::new(15.0, 500.0)).color(if on { ink() } else { ink2() })).child(tag(&a.output, on)))
                .child(text(a.prompt.clone()).font(TextStyle::new(12.0, 400.0).lh(18.0)).color(ink3()).wrap().max_lines(2).grow(1.0))
                .child(text(format!("echoscribe action {}", a.id)).font(mono(10.5)).color(faint()).max_lines(1)),
        );
    }
    tiles = tiles.child(
        sunk().key("at-new").w(256.0).h(132.0).center().gap(6.0).border(1.0, white(0.08)).role("button").label("New action").hover(white(0.02)).on_press(|s: &mut Ui| {
            let a = Action { id: slug("action"), ..Action::default() };
            let id = a.id.clone();
            s.cfg.actions.push(a);
            s.commit();
            select_action(s, &id);
        }).child(text("+").font(display(34.0)).color(ink3())).child(text("New action").font(small()).color(ink3())),
    );

    let palette = row()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .child(col().grow(1.0).min_w(300.0).gap(4.0).child(text("Actions, no speaking").font(display(26.0)).color(ink())).child(text("Select text and open the palette, or bind any action to its own key.").font(TextStyle::new(13.5, 400.0)).color(c("#8F8F97"))))
        .child(row().gap(10.0).items_center().child(chord(&s.cfg, "palette", false)).child(text("opens the palette").font(small()).color(ink3())));

    let editor = match s.cfg.actions.iter().find(|a| a.id == s.sel_action) {
        None => el(),
        Some(a) => {
            let mut personas = row().gap(8.0).flex_wrap().child(pill("ap-none".into(), "None", a.personality.is_empty(), |s: &mut Ui| with_action(s, |a| a.personality.clear())));
            for p in &s.cfg.personalities {
                let pid = p.id.clone();
                personas = personas.child(pill(format!("ap-{}", p.id), &p.name, a.personality == p.id, move |s: &mut Ui| {
                    let pid = pid.clone();
                    with_action(s, move |a| a.personality = pid);
                }));
            }
            let out_note = match a.output.as_str() {
                "Below" => "The result goes on a new paragraph after the selection; the original stays.",
                "Copy" => "The result goes to the clipboard; nothing in the app changes.",
                _ => "The result replaces the selection.",
            };
            panel(s, "a-editor")
                .w_full()
                .padding(28.0)
                .gap(22.0)
                .child(row().gap(14.0).items_end().flex_wrap().child(field("Name", input(&s.a_name, "a-name", "Make formal", false, |s| &mut s.a_name).on_submit(save_action))).child(col().gap(8.0).child(text("Bind it").font(small()).color(c("#8F8F97"))).child(well().h(42.0).px(14.0).center_y().child(text(format!("echoscribe action {}", a.id)).font(mono(12.5)).color(ink2()).selectable(true)))))
                .child(area("What to do with the selected text", multi(&s.a_prompt, "a-prompt", "Rewrite in a polished, professional tone.", |s| &mut s.a_prompt), 80.0))
                .child(row().gap(28.0).flex_wrap().child(col().gap(10.0).child(label("Result")).child(seg("a-out", &["Replace", "Below", "Copy"], &a.output, |s: &mut Ui, v: &str| {
                    let v = v.to_string();
                    with_action(s, move |a| a.output = v);
                })).child(text(out_note).font(small()).color(ink3()))).child(col().gap(10.0).grow(1.0).child(label("Personality")).child(personas)))
                .child({
                    let mut chain = row().gap(8.0).flex_wrap().items_center().child(label("Then run").mr(6.0));
                    for o in s.cfg.actions.iter().filter(|o| o.id != a.id) {
                        let (oid, on) = (o.id.clone(), a.chain.contains(&o.id));
                        chain = chain.child(pill(format!("ac-{}", o.id), &o.name, on, move |s: &mut Ui| {
                            let oid = oid.clone();
                            with_action(s, move |a| {
                                if a.chain.contains(&oid) {
                                    a.chain.retain(|x| *x != oid);
                                } else {
                                    a.chain.push(oid);
                                }
                            });
                        }));
                    }
                    chain
                })
                .child({
                    let mut groups: Vec<String> = s.cfg.rules.iter().map(|r| r.group.clone()).collect();
                    groups.sort();
                    groups.dedup();
                    let mut g = row().gap(8.0).flex_wrap().items_center().child(label("First in the palette for").mr(6.0));
                    for grp in groups {
                        let on = a.groups.contains(&grp);
                        let gv = grp.clone();
                        g = g.child(pill(format!("ag-{grp}"), &grp, on, move |s: &mut Ui| {
                            let gv = gv.clone();
                            with_action(s, move |a| {
                                if a.groups.contains(&gv) {
                                    a.groups.retain(|x| *x != gv);
                                } else {
                                    a.groups.push(gv);
                                }
                            });
                        }));
                    }
                    g
                })
                .child(row().gap(10.0).justify_end().child(danger("a-del", "Delete action", |s: &mut Ui, _| {
                    let id = s.sel_action.clone();
                    let Some(i) = s.cfg.actions.iter().position(|a| a.id == id) else { return };
                    let gone = s.cfg.actions.remove(i);
                    s.commit();
                    s.sel_action.clear();
                    s.toast_undo(format!("Action “{}” deleted", gone.name), move |s| {
                        s.cfg.actions.insert(i.min(s.cfg.actions.len()), gone.clone());
                        s.commit();
                        select_action(s, &gone.id);
                    });
                })).child(button_primary("a-save", "Save", save_action)))
        }
    };
    col().gap(36.0).child(hero).child(palette).child(tiles).child(editor)
}

// ---------------------------------------------------------------- Snippets

fn add_snippet(s: &mut Ui, tx: &mut Tx) {
    let (t, x) = (s.n_trigger.text.trim().to_string(), s.n_text.text.to_string());
    if t.is_empty() || x.trim().is_empty() {
        s.toast(if t.is_empty() { "Give it a trigger: what you'll say" } else { "Give it the text to insert" }, false, tx);
        return;
    }
    s.cfg.snippets.retain(|n| !n.trigger.eq_ignore_ascii_case(&t));
    s.cfg.snippets.push(Snippet { trigger: t.clone(), text: x });
    s.n_trigger.clear();
    s.n_text.clear();
    s.commit();
    s.toast(format!("Say “{t}” to insert it"), true, tx);
}

fn snippets(s: &Ui, cx: &Cx<Ui>) -> El {
    let mut list = panel(s, "snips").grow(1.3).min_w(440.0).py(8.0).child(row().px(22.0).py(12.0).justify_between().child(text(count(s.cfg.snippets.len(), "snippet", "snippets")).font(small()).color(ink2())).child(text("say it alone, or “insert …”").font(small()).color(faint())));
    for sn in &s.cfg.snippets {
        let t = sn.trigger.clone();
        list = list.child(rule()).child(
            row()
                .key(format!("sn-{}", sn.trigger))
                .px(22.0)
                .py(14.0)
                .gap(16.0)
                .items_start()
                .child(row().h(28.0).px(10.0).center().radius(8.0).fill(warm().alpha(0.08)).border(1.0, warm().alpha(0.25)).child(text(format!("“{}”", sn.trigger)).font(mono(12.0)).color(warm())))
                .child(text(sn.text.replace("\\n", "\n")).font(TextStyle::new(13.5, 400.0).lh(21.0)).color(ink()).wrap().grow(1.0).min_w(0.0).max_lines(4))
                .child(row().key(format!("sn-rm-{}", sn.trigger)).role("button").label("Remove snippet").size(26.0, 26.0).center().radius(7.0).hover(white(0.08)).on_press(move |s: &mut Ui| {
                    let Some(i) = s.cfg.snippets.iter().position(|n| n.trigger == t) else { return };
                    let gone = s.cfg.snippets.remove(i);
                    s.commit();
                    s.toast_undo(format!("Snippet “{}” removed", gone.trigger), move |s| {
                        s.cfg.snippets.insert(i.min(s.cfg.snippets.len()), gone.clone());
                        s.commit();
                    });
                }).child(text("×").font(TextStyle::new(15.0, 400.0)).color(ink3()))),
        );
    }
    if s.cfg.snippets.is_empty() {
        list = list.child(rule()).child(text("No snippets yet.").font(body()).color(ink3()).px(22.0).py(16.0));
    }
    let add = panel(s, "snip-add")
        .grow(1.0)
        .min_w(360.0)
        .padding(24.0)
        .gap(18.0)
        .child(field("Trigger", input(&s.n_trigger, "n-trigger", "my address", false, |s| &mut s.n_trigger)))
        .child(area("Text", multi(&s.n_text, "n-text", "Flat 12, Green Park…", |s| &mut s.n_text), 120.0))
        .child(text("Inserted exactly as written: no cleanup, no personality. Line breaks follow the app's rule.").font(small()).color(ink3()).wrap())
        .child(row().justify_end().child(button_primary("n-add", "Add snippet", add_snippet)));
    col().w_full().child(cue("Snippets", list)).child(cue("New snippet", add)).child(templates(s, cx))
}

fn add_template(s: &mut Ui, tx: &mut Tx) {
    let (n, p) = (s.t_name.text.trim().to_string(), s.t_prompt.text.trim().to_string());
    if n.is_empty() || p.is_empty() {
        s.toast(if n.is_empty() { "Give the template a name" } else { "Say what the template should turn your words into" }, false, tx);
        return;
    }
    let id = slug(&n);
    s.cfg.templates.retain(|t| t.id != id);
    s.cfg.templates.push(Template { id: id.clone(), name: n, prompt: p });
    s.t_name.clear();
    s.t_prompt.clear();
    s.commit();
    s.toast(format!("Bind it: echoscribe template {id}"), true, tx);
}

/// Templates: speak loosely, get a structured result (standup, email, PR description…).
fn templates(s: &Ui, _cx: &Cx<Ui>) -> El {
    let mut tiles = row().gap(16.0).flex_wrap();
    for t in &s.cfg.templates {
        let id = t.id.clone();
        let run = t.id.clone();
        tiles = tiles.child(
            sunk()
                .key(format!("tp-{}", t.id))
                .w(256.0)
                .h(140.0)
                .padding(16.0)
                .gap(8.0)
                .radius(18.0)
                .child(row().justify_between().items_center().child(text(t.name.clone()).font(TextStyle::new(15.0, 500.0)).color(ink())).child(
                    row().key(format!("tp-rm-{}", t.id)).role("button").label("Remove template").size(24.0, 24.0).center().radius(7.0).hover(white(0.08)).on_press(move |s: &mut Ui| {
                        let Some(i) = s.cfg.templates.iter().position(|x| x.id == id) else { return };
                        let gone = s.cfg.templates.remove(i);
                        s.commit();
                        s.toast_undo(format!("Template “{}” removed", gone.name), move |s| {
                            s.cfg.templates.insert(i.min(s.cfg.templates.len()), gone.clone());
                            s.commit();
                        });
                    }).child(text("×").font(TextStyle::new(14.0, 400.0)).color(ink3())),
                ))
                .child(text(t.prompt.clone()).font(TextStyle::new(12.0, 400.0).lh(18.0)).color(ink3()).wrap().max_lines(3).grow(1.0))
                .child(row().justify_between().items_center().child(text(format!("echoscribe template {}", t.id)).font(mono(10.5)).color(faint()).max_lines(1)).child(button(&format!("tp-go-{}", t.id), "Speak", move |s: &mut Ui, _| s.send(Cmd::Template(run.clone()))))),
        );
    }
    let add = panel(s, "tpl-add")
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .child(row().gap(14.0).items_end().flex_wrap().child(field("Name", input(&s.t_name, "t-name", "Bug report", false, |s| &mut s.t_name))).child(button_primary("t-add", "Add template", add_template)))
        .child(area("Shape the spoken words into", multi(&s.t_prompt, "t-prompt", "A bug report with Steps, Expected, Actual.", |s| &mut s.t_prompt), 70.0));
    col()
        .gap(20.0)
        .child(col().gap(4.0).child(text("Templates").font(display(26.0)).color(ink())).child(text("Talk loosely; it comes out structured. Run one from the palette or bind its command.").font(TextStyle::new(13.5, 400.0)).color(c("#8F8F97"))))
        .child(tiles)
        .child(add)
}


