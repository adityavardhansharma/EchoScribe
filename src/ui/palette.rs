//! The actions palette (Super Ctrl Space): a small window that opens over your work, shows
//! what's selected, filters actions as you type, and runs one on Enter. It closes first so the
//! result lands in the app you came from.

use std::sync::mpsc::Sender;
use std::time::Duration;

use rune::{Color, Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, el, row, text, text_input};

use super::kit::*;
use crate::config::{Action, Config};
use crate::engine::Cmd;

/// One row: an action, a template, or a built-in.
#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub hint: String,
    pub tag: String,
    pub cmd: Run,
}

#[derive(Clone)]
pub enum Run {
    Action(String),
    Template(String),
    Speak,
    Note,
}

pub struct Palette {
    pub query: TextEdit,
    pub sel: usize,
    pub actions: Vec<Item>,
    pub engine: Option<Sender<Cmd>>,
    pub selection: String,
}

impl Palette {
    pub fn new() -> Palette {
        Palette { query: TextEdit::new(""), sel: 0, actions: items(), engine: None, selection: String::new() }
    }

    /// Fresh state each time it opens: current actions, the selection, an empty focused search.
    pub fn reset(&mut self) {
        self.actions = items();
        self.query.clear();
        self.query.focused = true;
        self.sel = 0;
        self.selection = crate::context::selection();
    }

    fn matches(&self) -> Vec<&Item> {
        let q = self.query.text.to_lowercase();
        self.actions.iter().filter(|a| q.is_empty() || a.name.to_lowercase().contains(&q) || a.hint.to_lowercase().contains(&q)).collect()
    }

    fn run(&mut self, run: Run, tx: &mut Tx) {
        tx.close_window();
        if let Some(e) = self.engine.clone() {
            std::thread::spawn(move || {
                // Let focus go back to the app the text is in.
                std::thread::sleep(Duration::from_millis(220));
                let _ = e.send(match run {
                    Run::Action(id) => Cmd::Action(id),
                    Run::Template(id) => Cmd::Template(id),
                    Run::Speak => Cmd::Speak,
                    Run::Note => Cmd::Note,
                });
            });
        }
    }
}

/// Actions first (those meant for the current app's group at the top), then templates and
/// built-ins.
fn items() -> Vec<Item> {
    let cfg = Config::load();
    let app = crate::engine::read_last_app();
    let group = cfg.rule_for(&app.class, &app.title).group;
    let mut acts: Vec<&Action> = cfg.actions.iter().collect();
    acts.sort_by_key(|a| !a.groups.contains(&group));
    let mut v: Vec<Item> = acts
        .into_iter()
        .map(|a| Item {
            name: a.name.clone(),
            hint: if a.chain.is_empty() { a.prompt.clone() } else { format!("{} → then {}", a.prompt, a.chain.join(", ")) },
            tag: if a.groups.contains(&group) { format!("{} · {group}", a.output) } else { a.output.clone() },
            cmd: Run::Action(a.id.clone()),
        })
        .collect();
    v.extend(cfg.templates.iter().map(|t| Item { name: format!("Speak a {}", t.name.to_lowercase()), hint: t.prompt.clone(), tag: "Template".into(), cmd: Run::Template(t.id.clone()) }));
    v.push(Item { name: "Read aloud".into(), hint: "Speak the selection with Sarvam".into(), tag: "Voice".into(), cmd: Run::Speak });
    v.push(Item { name: "Add a note".into(), hint: "Dictate into the scratchpad".into(), tag: "Notes".into(), cmd: Run::Note });
    v
}

/// The list shows at most this many; the keyboard stays inside it.
const SHOWN: usize = 30;

fn on_key(s: &mut Palette, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let n = s.matches().len().min(SHOWN);
    // Typing narrows the list under the selection; keep it on a row that's still there.
    s.sel = s.sel.min(n.saturating_sub(1));
    match ev.key {
        Key::Down => s.sel = (s.sel + 1).min(n.saturating_sub(1)),
        Key::Up => s.sel = s.sel.saturating_sub(1),
        Key::Escape => tx.close_window(),
        Key::Enter => {
            if let Some(run) = s.matches().get(s.sel).map(|a| a.cmd.clone()) {
                s.run(run, tx);
            }
        }
        _ => return false,
    }
    true
}

pub fn view(s: &Palette, _cx: &mut Cx<Palette>) -> El {
    let words = s.selection.split_whitespace().count();
    let preview: String = s.selection.split_whitespace().take(14).collect::<Vec<_>>().join(" ");
    let more = if words > 14 { "…" } else { "" };
    let found = s.matches();
    let sel = s.sel.min(found.len().min(SHOWN).saturating_sub(1));
    let search = row()
        .key("search")
        .h(58.0)
        .px(20.0)
        .gap(14.0)
        .items_center()
        .child(super::pages::glyph(18.0, ink()))
        .child(
            text_input(&s.query, TextStyle::new(17.0, 400.0))
                .key("q")
                .grow(1.0)
                .single_line()
                .color(ink())
                .placeholder("Do what with the selection?", faint())
                .on_edit(|s: &mut Palette| &mut s.query)
                .on_input_key(on_key),
        )
        .child(row().h(22.0).px(7.0).center().radius(6.0).border(1.0, white(0.1)).child(text("esc").font(mono(10.5)).color(ink3())));
    let sel_line = row()
        .px(20.0)
        .py(10.0)
        .gap(10.0)
        .items_center()
        .fill(if words > 0 { warm().alpha(0.04) } else { bad().alpha(0.05) })
        .child(led(Some(if words > 0 { warm() } else { bad() })))
        .child(text(if words > 0 { format!("{} selected · “{preview}{more}”", count(words, "word", "words")) } else { "Nothing selected. Select text in your app first.".into() }).font(small()).color(ink2()).max_lines(1).grow(1.0).min_w(0.0));
    let mut list = col().key("list").w_full().py(6.0).px(8.0).gap(2.0).grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false });
    let none = found.is_empty();
    for (i, a) in found.into_iter().enumerate().take(SHOWN) {
        let on = i == sel;
        let run = a.cmd.clone();
        let mut r = row()
            .key(format!("pa-{i}-{}", a.name))
            .role("option")
            .label(a.name.clone())
            .h(52.0)
            .px(14.0)
            .gap(14.0)
            .items_center()
            .radius(12.0)
            .motion(SNAP)
            .on_press_tx(move |s: &mut Palette, tx| s.run(run.clone(), tx))
            .child(col().grow(1.0).min_w(0.0).gap(2.0).child(text(a.name.clone()).font(TextStyle::new(14.0, 500.0)).color(if on { c("#0B0B0C") } else { ink() })).child(text(a.hint.clone()).font(small()).color(if on { c("#3A3A40") } else { ink3() }).max_lines(1)))
            .child(text(a.tag.to_uppercase()).font(TextStyle::new(10.0, 500.0).mono().tracking(1.1)).color(if on { c("#3A3A40") } else { faint() }));
        r = if on { r.fill(c("#E4E6EA")).gradient(Color::WHITE, c("#CFD1D6")).shadow(4.0, 14.0, black(0.6)) } else { r.hover(white(0.05)) };
        list = list.child(r);
    }
    if none {
        list = list.child(text("No action matches. Add one in EchoScribe → Style → Actions.").font(body()).color(ink3()).px(14.0).py(14.0));
    }
    let foot = row().px(20.0).py(12.0).gap(18.0).child(text("↑↓ choose").font(mono(11.0)).color(faint())).child(text("enter run").font(mono(11.0)).color(faint())).child(text("esc close").font(mono(11.0)).color(faint()));
    let card = col()
        .key("card")
        .w_full()
        .h_full()
        .radius(22.0)
        .fill(c("#121214").alpha(0.94))
        .border(1.0, white(0.09))
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: warm().alpha(0.14), inset: true })
        .clip_rounded(22.0)
        .child(search)
        .child(rule())
        .child(sel_line)
        .child(rule())
        .child(list)
        .child(rule())
        .child(foot);
    el().w_full().h_full().fill(stage()).padding(0.0).child(card)
}
