//! The landing pad: when a dictation finishes with nowhere to type (no window focused, or focus
//! on a bare window rather than a field), the text waits here instead of being lost. Edit it,
//! copy it, or click into the right field and press Insert.

use std::sync::mpsc::Sender;
use std::time::Duration;

use rune::{Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, el, row, text, text_input};

use super::kit::*;
use crate::engine::Cmd;

pub struct Landing {
    pub text: TextEdit,
    pub engine: Option<Sender<Cmd>>,
}

impl Landing {
    pub fn new() -> Landing {
        Landing { text: TextEdit::new(""), engine: None }
    }

    pub fn hold(&mut self, t: String) {
        self.text.replace_text(t);
        self.text.focused = true;
    }

    /// Closes first, so the text lands in the window that was focused before the pad.
    fn insert(&mut self, tx: &mut Tx) {
        let t = self.text.text.clone();
        tx.close_window();
        if let Some(e) = self.engine.clone() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(350));
                let _ = e.send(Cmd::Insert(t));
            });
        }
    }
}

fn on_key(s: &mut Landing, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Escape => tx.close_window(),
        Key::Enter if ev.mods.ctrl => s.insert(tx),
        _ => return false,
    }
    true
}

pub fn view(s: &Landing, _cx: &mut Cx<Landing>) -> El {
    let words = s.text.text.split_whitespace().count();
    let card = col()
        .key("card")
        .w_full()
        .h_full()
        .padding(22.0)
        .gap(16.0)
        .radius(22.0)
        .fill(c("#121214").alpha(0.95))
        .border(1.0, white(0.09))
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: warm().alpha(0.14), inset: true })
        .clip_rounded(22.0)
        .child(
            row()
                .gap(10.0)
                .items_center()
                .child(led(Some(warm())))
                .child(text("Nowhere to type").font(TextStyle::new(15.0, 600.0)).color(ink()))
                .child(el().grow(1.0))
                .child(text(count(words, "word", "words")).font(mono(11.0)).color(faint())),
        )
        .child(text("No text field had focus, so nothing was typed. Click where it should go, then Insert. It's in History either way.").font(small()).color(ink3()).wrap())
        .child(
            well()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(14.0)
                .child(text_input(&s.text, TextStyle::new(14.5, 400.0).lh(23.0)).key("held").w_full().color(ink()).on_edit(|s: &mut Landing| &mut s.text).on_input_key(on_key)),
        )
        .child(
            row()
                .gap(10.0)
                .justify_end()
                .child(button("dismiss", "Dismiss", |_: &mut Landing, tx| tx.close_window()))
                .child(button("copy", "Copy", |s: &mut Landing, tx| {
                    crate::output::copy(&s.text.text);
                    tx.close_window();
                }))
                .child(button_primary("insert", "Insert · Ctrl Enter", |s: &mut Landing, tx| s.insert(tx))),
        );
    el().w_full().h_full().fill(stage()).child(card)
}
