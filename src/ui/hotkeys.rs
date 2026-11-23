//! Recording a shortcut, the way Raycast does it: click the field, press the keys, done.
//! Escape cancels, Backspace clears. A shortcut another EchoScribe action has is refused; one
//! Hyprland had for something else is taken, and the toast says what it replaced.
//!
//! Hyprland runs its binds before a window sees a key, so while a field records, the app
//! switches Hyprland to an empty submap (`hypr::recording`): Super chords then arrive here.

use rune::{El, Key, KeyEvent, Modifier, Mods, TextStyle, Tx, row, text};

use super::Ui;
use super::kit::*;
use crate::hypr;

pub struct Rec {
    pub id: &'static str,
    /// Modifiers held right now, shown live in the field.
    pub mods: Mods,
    /// A modifier pressed with nothing after it yet: released alone, it is the shortcut.
    lone: Option<Modifier>,
    pub err: Option<String>,
    /// Which recording this is, so an old timeout doesn't end a newer one.
    turn: u64,
}

impl Rec {
    /// A recorder mid-chord, for the snapshot scene (Hyprland is not touched).
    pub fn preview(id: &'static str) -> Rec {
        Rec { id, mods: Mods { logo: true, ctrl: true, cmd: true, ..Mods::default() }, lone: None, err: None, turn: 0 }
    }
}

/// Recording gives up after this long, so Hyprland is never left without its binds.
const GIVE_UP_MS: u64 = 15_000;

pub fn start(s: &mut Ui, id: &'static str, tx: &mut Tx) {
    static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let turn = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let already = s.rec.is_some();
    s.rec = Some(Rec { id, mods: Mods::default(), lone: None, err: None, turn });
    tx.blur();
    if !already {
        hypr::recording(true);
    }
    s.later(GIVE_UP_MS, move |s| {
        if s.rec.as_ref().is_some_and(|r| r.turn == turn) {
            cancel(s);
        }
    });
}

pub fn cancel(s: &mut Ui) {
    if s.rec.take().is_some() {
        hypr::recording(false);
    }
}

/// Saves a shortcut ("" clears it), rewrites the Hyprland file and reloads.
fn assign(s: &mut Ui, id: &'static str, keys: String, tx: &mut Tx) {
    let Some(a) = hypr::act(id) else { return };
    let replaced = if keys.is_empty() { None } else { hypr::taken_by(&s.cfg, &keys) };
    let before = s.cfg.hotkeys.get(id).cloned();
    if keys == a.default {
        s.cfg.hotkeys.remove(id);
    } else {
        s.cfg.hotkeys.insert(id.to_string(), keys.clone());
    }
    cancel(s);
    s.commit();
    let written = hypr::install(&s.cfg);
    s.hotkeys_ok = hypr::installed();
    s.push_overlay_prefs();
    let shown = hypr::caps(&keys).join(" ");
    let undo = move |s: &mut Ui| {
        match &before {
            Some(k) => s.cfg.hotkeys.insert(id.to_string(), k.clone()),
            None => s.cfg.hotkeys.remove(id),
        };
        s.commit();
        let _ = hypr::install(&s.cfg);
        s.push_overlay_prefs();
    };
    match (written, hypr::errors()) {
        (Err(e), _) => s.toast(format!("Couldn't write the shortcut: {e}"), false, tx),
        (_, Some(e)) => s.toast(format!("Hyprland didn't accept it: {e}"), false, tx),
        _ if keys.is_empty() => s.toast_undo(format!("{} has no shortcut now", a.title), undo),
        _ => match replaced {
            Some(what) => s.toast_undo(format!("{} is now {shown} · it was “{what}”", a.title), undo),
            None => s.toast_undo(format!("{} is now {shown}", a.title), undo),
        },
    }
}

fn held(m: Mods) -> bool {
    m.shift || m.ctrl || m.alt || m.logo
}

/// A right-hand modifier can be a shortcut on its own; a left one is needed for everything else.
fn lone_name(m: Modifier) -> Option<&'static str> {
    Some(match m {
        Modifier::ControlRight => "CONTROL_R",
        Modifier::AltRight => "ALT_R",
        Modifier::ShiftRight => "SHIFT_R",
        Modifier::SuperRight => "SUPER_R",
        _ => return None,
    })
}

fn char_name(c: char) -> Option<String> {
    Some(match c {
        'a'..='z' => c.to_ascii_uppercase().to_string(),
        'A'..='Z' | '0'..='9' => c.to_string(),
        ' ' => "SPACE".into(),
        '.' => "PERIOD".into(),
        ',' => "COMMA".into(),
        '/' => "SLASH".into(),
        ';' => "SEMICOLON".into(),
        '\'' => "APOSTROPHE".into(),
        '[' => "BRACKETLEFT".into(),
        ']' => "BRACKETRIGHT".into(),
        '\\' => "BACKSLASH".into(),
        '-' => "MINUS".into(),
        '=' => "EQUAL".into(),
        '`' => "GRAVE".into(),
        _ => return None,
    })
}

/// The Hyprland spelling of a key press, or why it can't be a shortcut. `base` is what the key
/// types with no modifiers held (so Shift+1 is `1`, not `!`).
pub fn chord(key: &Key, mods: Mods, base: Option<char>) -> Result<String, &'static str> {
    const NO: &str = "That key can't be a shortcut";
    let (name, needs_mod) = match key {
        Key::Command(c) => (char_name(base.unwrap_or(*c)).or_else(|| char_name(*c)).ok_or(NO)?, true),
        Key::Text(t) => {
            let mut it = t.chars();
            let (Some(c), None) = (it.next(), it.next()) else { return Err(NO) };
            (char_name(base.unwrap_or(c)).or_else(|| char_name(c)).ok_or(NO)?, true)
        }
        Key::Function(n) => (format!("F{n}"), false),
        Key::Enter => ("RETURN".into(), true),
        Key::Tab => ("TAB".into(), true),
        Key::Backspace => ("BACKSPACE".into(), true),
        Key::Delete => ("DELETE".into(), true),
        Key::Insert => ("INSERT".into(), false),
        Key::Home => ("HOME".into(), true),
        Key::End => ("END".into(), true),
        Key::PageUp => ("PAGE_UP".into(), true),
        Key::PageDown => ("PAGE_DOWN".into(), true),
        Key::Left => ("LEFT".into(), true),
        Key::Right => ("RIGHT".into(), true),
        Key::Up => ("UP".into(), true),
        Key::Down => ("DOWN".into(), true),
        Key::PrintScreen => ("PRINT".into(), false),
        Key::Pause => ("PAUSE".into(), false),
        _ => return Err(NO),
    };
    if needs_mod && !(mods.ctrl || mods.alt || mods.logo) {
        return Err("Add Super, Ctrl or Alt");
    }
    let mut parts: Vec<&str> = Vec::new();
    for (on, m) in [(mods.logo, "SUPER"), (mods.ctrl, "CTRL"), (mods.alt, "ALT"), (mods.shift, "SHIFT")] {
        if on {
            parts.push(m);
        }
    }
    parts.push(&name);
    Ok(parts.join(" + "))
}

/// Every key while a field records. Always takes the key.
pub fn on_key(s: &mut Ui, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(mut rec) = s.rec.take() else { return false };
    let id = rec.id;
    let picked: Result<String, String> = match &ev.key {
        Key::Modifier { modifier, pressed: true } => {
            rec.lone = Some(*modifier);
            rec.mods = ev.mods;
            rec.err = None;
            s.rec = Some(rec);
            return true;
        }
        Key::Modifier { modifier, pressed: false } => {
            let alone = rec.lone == Some(*modifier) && !held(ev.mods);
            rec.lone = None;
            rec.mods = ev.mods;
            if !alone {
                s.rec = Some(rec);
                return true;
            }
            lone_name(*modifier).map(str::to_string).ok_or_else(|| "On its own, only a right-hand modifier works".to_string())
        }
        Key::Escape if !held(ev.mods) => {
            s.rec = Some(rec);
            cancel(s);
            return true;
        }
        Key::Backspace | Key::Delete if !held(ev.mods) => Ok(String::new()),
        key => {
            rec.lone = None;
            rec.mods = ev.mods;
            chord(key, ev.mods, tx.key_base()).map_err(str::to_string)
        }
    };
    let clash = |keys: &str| hypr::ACTS.iter().find(|a| a.id != id && !keys.is_empty() && hypr::combo(&s.cfg, a.id) == keys).map(|a| a.title);
    match picked {
        Ok(keys) => match clash(&keys) {
            Some(other) => {
                rec.err = Some(format!("{} is already {other}", hypr::caps(&keys).join(" ")));
                s.rec = Some(rec);
            }
            None => {
                s.rec = Some(rec);
                assign(s, id, keys, tx);
            }
        },
        Err(e) => {
            rec.err = Some(e);
            s.rec = Some(rec);
        }
    }
    true
}

/// The shortcut field of one action row: its keycaps, or the recorder while it listens.
pub fn field(s: &Ui, a: &'static hypr::Act) -> El {
    let id = a.id;
    let keys = hypr::combo(&s.cfg, id);
    let slot = |key: String| row().key(key).h(44.0).px(8.0).gap(4.0).items_center().justify_end().radius(12.0);
    if let Some(rec) = s.rec.as_ref().filter(|r| r.id == id) {
        let mut caps = row().gap(4.0).items_center();
        let mut any = false;
        for (on, m) in [(rec.mods.logo, "Super"), (rec.mods.ctrl, "Ctrl"), (rec.mods.alt, "Alt"), (rec.mods.shift, "Shift")] {
            if on {
                caps = caps.child(keycap(m, true, false));
                any = true;
            }
        }
        // No frame: the caps light up where the shortcut sits, and the hint takes Reset's place,
        // so the row keeps its height and nothing jumps.
        let prompt = if any { caps.child(text("+").font(mono(12.0)).color(amber())) } else { caps.child(text("Press keys…").font(TextStyle::new(13.0, 500.0)).color(amber())) };
        let hint = match &rec.err {
            Some(e) => text(e.clone()).font(small()).color(bad()),
            None => text("Esc cancels · ⌫ clears").font(small()).color(ink3()),
        };
        return row().gap(14.0).items_center().child(hint).child(slot(format!("hk-{id}")).child(prompt));
    }
    let mut caps = slot(format!("hk-{id}"))
        .role("button")
        .label(format!("Change the shortcut for {}", a.title))
        .border(1.0, white(0.0))
        .hover(white(0.05))
        .press_scale(0.98)
        .on_press_tx(move |s: &mut Ui, tx: &mut Tx| start(s, id, tx));
    if keys.is_empty() {
        caps = caps.child(text("Record shortcut").font(TextStyle::new(13.0, 500.0)).color(ink3()));
    }
    for k in hypr::caps(&keys) {
        caps = caps.child(keycap(&k, false, false));
    }
    let mut r = row().gap(8.0).items_center();
    if keys != a.default {
        r = r.child(
            row()
                .key(format!("hk-reset-{id}"))
                .role("button")
                .label(format!("Reset {} to {}", a.title, hypr::caps(a.default).join(" ")))
                .h(28.0)
                .px(10.0)
                .center()
                .radius(8.0)
                .hover(white(0.07))
                .on_press_tx(move |s: &mut Ui, tx: &mut Tx| reset(s, id, tx))
                .child(text("Reset").font(small()).color(ink3())),
        );
    }
    r.child(caps)
}

fn reset(s: &mut Ui, id: &'static str, tx: &mut Tx) {
    let Some(a) = hypr::act(id) else { return };
    if let Some(other) = hypr::ACTS.iter().find(|o| o.id != id && hypr::combo(&s.cfg, o.id) == a.default) {
        s.toast(format!("{} is on {} now. Change that one first.", hypr::caps(a.default).join(" "), other.title), false, tx);
        return;
    }
    assign(s, id, a.default.to_string(), tx);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(logo: bool, ctrl: bool, alt: bool, shift: bool) -> Mods {
        Mods { shift, cmd: ctrl, alt, ctrl, logo }
    }

    #[test]
    fn chords_come_out_in_hyprlands_spelling() {
        assert_eq!(chord(&Key::Command('n'), m(true, true, false, false), Some('n')).unwrap(), "SUPER + CTRL + N");
        assert_eq!(chord(&Key::Text(" ".into()), m(true, true, false, false), Some(' ')).unwrap(), "SUPER + CTRL + SPACE");
        assert_eq!(chord(&Key::Command('.'), m(true, true, false, false), None).unwrap(), "SUPER + CTRL + PERIOD");
        assert_eq!(chord(&Key::Text("!".into()), m(false, false, true, true), Some('1')).unwrap(), "ALT + SHIFT + 1");
        assert_eq!(chord(&Key::Function(9), Mods::default(), None).unwrap(), "F9");
    }

    #[test]
    fn a_plain_or_shifted_key_is_refused() {
        assert!(chord(&Key::Text("a".into()), Mods::default(), Some('a')).is_err());
        assert!(chord(&Key::Text("A".into()), m(false, false, false, true), Some('a')).is_err());
        assert!(chord(&Key::Enter, Mods::default(), None).is_err());
    }
}
