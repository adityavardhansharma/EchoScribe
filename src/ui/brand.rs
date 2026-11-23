//! The EchoScribe mark: a microphone drawn as its own waveform. A tall capsule (the mic head)
//! holds three bars of a voice; an ember, the spark of the voice leaving, floats above it; a
//! cradle and stand hold it up. Small, it's a crisp single-colour glyph with an ember dot. On
//! Home it's the instrument itself: the bars are your live levels, real flames (rune-fx) rise
//! off them as you speak, an arc of charge runs round it while the words are worked on, and
//! sparks burst when they land.

use rune::{Color, El, effect, el};

use super::fx;
use super::kit::*;
use super::Ui;
use crate::engine::{Cmd, Phase};

/// The glyph, in a `size`×`size` box. `lit` makes the ember ember-coloured.
pub fn mark(size: f32, color: Color, lit: bool) -> El {
    let u = size / 112.0;
    let at = |e: El, x: f32, y: f32| e.absolute(x * u, y * u);
    let stroke = 7.0 * u;
    let bar = |x: f32, y: f32, h: f32| at(el().size(8.0 * u, h * u).radius(4.0 * u).fill(color), x, y);
    // The cradle: the bottom of a ring, shown through a clip.
    // Geometry (in a 112 box): head 34,14 44×60; cradle ring centred 56,54 r34, its part below
    // y 62; stem 88–99; base 99–106; ember centred 56,5.
    let cradle = at(
        el().size(72.0 * u, 30.0 * u).clip_rounded(0.0).child(el().size(72.0 * u, 72.0 * u).radius(36.0 * u).border(stroke, color).absolute(0.0, -42.0 * u)),
        20.0,
        62.0,
    );
    el().size(size, size)
        .child(at(el().size(44.0 * u, 60.0 * u).radius(22.0 * u).border(stroke, color), 34.0, 14.0))
        .child(bar(43.0, 36.0, 18.0))
        .child(bar(52.0, 28.0, 34.0))
        .child(bar(61.0, 33.0, 24.0))
        .child(cradle)
        .child(at(el().size(7.0 * u, 12.0 * u).fill(color), 52.5, 89.0))
        .child(at(el().size(36.0 * u, 7.0 * u).radius(3.5 * u).fill(color), 38.0, 99.0))
        .child(at(el().size(8.0 * u, 8.0 * u).radius(1.5 * u).rotate(std::f32::consts::FRAC_PI_4).fill(if lit { ember() } else { color }), 52.0, 1.0))
}

/// What the instrument is doing, as one colour and a few words.
pub struct Tone {
    pub hue: f32,
    pub color: Color,
    pub word: &'static str,
}

pub fn tone(s: &Ui) -> Tone {
    match &s.phase {
        Phase::Listening { .. } => Tone { hue: fx::EMBER, color: ember(), word: "Listening" },
        Phase::Transcribing { .. } => Tone { hue: fx::VOLT, color: volt(), word: "Transcribing" },
        Phase::Cleaning { .. } => Tone { hue: fx::VOLT, color: volt(), word: "Cleaning up" },
        Phase::Working { .. } => Tone { hue: fx::VIOLET, color: violet(), word: "Working" },
        Phase::Done { .. } => Tone { hue: fx::MINT, color: ok(), word: "Landed" },
        Phase::Error(_) => Tone { hue: fx::RED, color: bad(), word: "Didn't work" },
        Phase::Notice(_) => Tone { hue: fx::CREAM, color: warm(), word: "Heads up" },
        Phase::Idle if !s.cfg.enabled => Tone { hue: fx::CREAM, color: faint(), word: "Off" },
        Phase::Idle => Tone { hue: fx::CREAM, color: ok(), word: "Ready" },
    }
}

/// Bars each side of the disc.
const WING: usize = 28;

/// Home's instrument: a glass disc in a chrome bezel, with your voice running through it.
/// The waveform passes behind the glass (which bends it); flames rise off the disc while you
/// speak, charge runs round it while the words are worked on, and sparks fly when they land.
pub fn hero(s: &Ui, headline: String, sub: String) -> El {
    let listening = s.listening();
    let working = matches!(s.phase, Phase::Transcribing { .. } | Phase::Cleaning { .. } | Phase::Working { .. });
    let failed = matches!(s.phase, Phase::Error(_));
    let t = tone(s);
    let level = s.levels.last().copied().unwrap_or(0.0);
    let (disc, pad) = (132.0, 44.0);
    let bx = disc + pad * 2.0;
    let top = 28.0;

    // The waveform: the newest sound is at the disc and older sound runs out to both sides.
    let n = s.levels.len();
    let mut wings = rune::row().key("wings").h(120.0).gap(8.0).items_center().justify_center().pin(Some(0.0), Some(top + bx / 2.0 - 60.0), Some(0.0), None).inert();
    for i in 0..(WING * 2 + 1) {
        let d = (i as i32 - WING as i32).unsigned_abs() as usize;
        let far = d as f32 / WING as f32;
        let (h, col) = if listening || working {
            let lv = s.levels.get(n.saturating_sub(1 + d)).copied().unwrap_or(0.0);
            let h = 4.0 + lv * 92.0 * (1.0 - far.powf(1.5) * 0.65);
            (h, if listening { ember().alpha(1.0 - far * 0.8) } else { volt().alpha(0.7 - far * 0.55) })
        } else {
            let rest = ((d as f32 * 0.9).sin() * (d as f32 * 0.37).cos()).abs();
            (4.0 + rest * 26.0 * (1.0 - far), white(0.16 - far * 0.12))
        };
        let mut b = el().w(3.0).h(h).radius(1.5).fill(col).motion(rune::Spring::new(0.14 + d as f32 * 0.004, 0.12));
        if listening {
            b = b.linear_gradient(0.0, [(0.0, ember().alpha(1.0 - far * 0.8)), (0.5, c("#FFE2C8").alpha(1.0 - far * 0.85)), (1.0, ember().alpha(1.0 - far * 0.8))]);
        }
        wings = wings.child(b);
    }

    // Slots the size of the disc, stacked: light and fire under it, glass, then the bezel and
    // whatever crackles over it.
    let slot = |mark: u32, data: [f32; 4], bleed: f32| effect(mark).effect_data(data).effect_bleed(bleed).size(disc, disc).radius(disc / 2.0).absolute(pad, pad).inert();
    let mut stack = el().key("orb-box").size(bx, bx);
    stack = stack.child(if listening {
        slot(fx::GLOW, [1.0, t.hue, level, 22.0], 90.0)
    } else if working || failed {
        slot(fx::BEAT, [if failed { 1.0 } else { 0.0 }, t.hue, 0.7, 34.0], 60.0)
    } else {
        slot(fx::HALO, [fx::CREAM, 0.34, 20.0, 0.0], 70.0)
    });
    if listening {
        stack = stack.child(slot(fx::FIRE, [level, fx::EMBER, 86.0, 14.0], 110.0));
    }
    let face = el()
        .key("orb")
        .role("button")
        .label(if listening { "Send" } else { "Dictate" })
        .focusable(true)
        .size(disc, disc)
        .radius(disc / 2.0)
        .absolute(pad, pad)
        .box_shadow(rune::Shadow { x: 0.0, y: 18.0, blur: 44.0, spread: 0.0, color: black(0.7), inset: false })
        .press_scale(0.95)
        .on_press(|s: &mut Ui| {
            if s.listening() {
                s.send(Cmd::Stop)
            } else {
                s.send(Cmd::Start { model: None, slot: None })
            }
        })
        .child(fx_layer(fx::LENS, [0.0, 26.0, 22.0, 0.0]).effect_backdrop(true).radius(disc / 2.0))
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(disc / 2.0).radial_gradient([0.5, 0.5], disc / 2.0, [(0.0, black(0.5)), (0.6, black(0.28)), (1.0, black(0.05))]).inert())
        .child(rune::row().w_full().h_full().center().inert().child(mark(50.0, if listening { c("#FFE9DC") } else { ink() }, true)))
        // The bezel: a tube of liquid metal that turns gold while it hears you.
        .child(effect(fx::METAL).effect_data([if listening { 1.0 } else { 0.0 }, 7.0, if listening || working { 1.0 } else { 0.0 }, 0.0]).size(disc + 12.0, disc + 12.0).radius(disc / 2.0 + 6.0).absolute(-6.0, -6.0).inert());
    stack = stack.child(face);
    if working {
        stack = stack.child(slot(fx::BOLT, [1.0, t.hue, 0.45, 0.0], 40.0));
    }
    stack = stack.child(slot(fx::RING, [fx::MINT, 0.0, 0.0, 0.0], 0.0).size(bx + 240.0, bx + 240.0).radius(bx).absolute(-120.0, -120.0)).child(slot(fx::SPARK, [fx::MINT, 22.0, 7.0, 0.0], 80.0));

    let status = rune::row().gap(8.0).items_center().child(led(Some(t.color))).child(label(t.word));
    let hands_free = matches!(s.phase, Phase::Listening { locked: true, .. });
    let hint = rune::row().gap(8.0).items_center().child(label(if hands_free { "Tap to send" } else if listening { "Release to send" } else { "Hold to talk" })).child(chord(&s.cfg, "dictate", listening));
    let said = if listening && !s.live_text.is_empty() { s.live_text.clone() } else { sub };
    let mut card = el()
        .key("hero")
        .w_full()
        .h(388.0)
        .radius(26.0)
        .fill(c("#0B0B0E"))
        .radial_gradient([0.5, 0.34], [560.0, 320.0], [(0.0, t.color.alpha(if listening { 0.2 } else { 0.07 })), (0.6, t.color.alpha(0.02)), (1.0, Color::TRANSPARENT)])
        .border(1.0, if listening { ember().alpha(0.4) } else { white(0.07) })
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: black(0.55), inset: false })
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.07), inset: true })
        .clip_rounded(26.0)
        .motion(MORPH)
        .child(fx_layer(fx::AURORA, [t.hue, if listening { 0.1 + level * 0.1 } else if working { 0.1 } else { 0.045 }, if listening || working { 1.0 } else { 0.0 }, 0.0]).radius(26.0))
        .child(fx_layer(fx::GRAIN, [0.035, 0.0, 0.0, 0.0]).radius(26.0))
        .child(wings)
        .child(
            rune::col()
                .w_full()
                .h_full()
                .items_center()
                .pt(top)
                .child(stack)
                .child(rune::text(headline).font(display(30.0)).color(ink()).max_lines(1).mt(-6.0))
                .child(rune::text(said).font(rune::TextStyle::new(13.5, 400.0)).color(ink2()).max_w(620.0).max_lines(2).mt(8.0)),
        )
        .child(rune::row().pin(Some(22.0), Some(20.0), Some(22.0), None).justify_between().items_center().child(status).child(hint));
    if working {
        card = card.child(fx_layer(fx::BOLT, [0.0, t.hue, 0.6, 0.0]).radius(26.0));
    }
    card
}

/// The same mark as RGBA pixels, for the tray (white on transparent, with the ember lit).
pub fn tray_pixels(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    let u = n as f32 / 112.0;
    let ink = [240u8, 240, 242];
    let emb = [255u8, 106, 61];
    // Signed distance to a rounded rect (in glyph units).
    let rr = |x: f32, y: f32, rx: f32, ry: f32, w: f32, h: f32, r: f32| {
        let (cx, cy) = (rx + w / 2.0, ry + h / 2.0);
        let (qx, qy) = ((x - cx).abs() - (w / 2.0 - r), (y - cy).abs() - (h / 2.0 - r));
        (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r
    };
    for py in 0..n {
        for pxi in 0..n {
            let (x, y) = ((pxi as f32 + 0.5) / u, (py as f32 + 0.5) / u);
            let mut cov: f32 = 0.0;
            let mut col = ink;
            let aa = 0.7 / u;
            let mut add = |d: f32, c: [u8; 3]| {
                let a = (0.5 - d / aa).clamp(0.0, 1.0);
                if a > cov {
                    cov = a;
                    col = c;
                }
            };
            // Capsule outline.
            add(rr(x, y, 34.0, 14.0, 44.0, 60.0, 22.0).abs() - 3.5, ink);
            // Bars.
            add(rr(x, y, 43.0, 36.0, 8.0, 18.0, 4.0), ink);
            add(rr(x, y, 52.0, 28.0, 8.0, 34.0, 4.0), ink);
            add(rr(x, y, 61.0, 33.0, 8.0, 24.0, 4.0), ink);
            // Cradle: the lower half of a ring.
            if y > 62.0 {
                add(((x - 56.0).hypot(y - 56.0) - 32.5).abs() - 3.5, ink);
            }
            add(rr(x, y, 52.5, 89.0, 7.0, 12.0, 0.0), ink);
            add(rr(x, y, 38.0, 99.0, 36.0, 7.0, 3.5), ink);
            // The ember (a diamond).
            add(((x - 56.0).abs() + (y - 5.5).abs()) - 5.5, emb);
            let i = (py * n + pxi) * 4;
            px[i..i + 3].copy_from_slice(&col);
            px[i + 3] = (cov * 255.0) as u8;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_mark_ascii() {
        let n = 40;
        let px = super::tray_pixels(n);
        let mut out = String::new();
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) * 4;
                out.push(match (px[i + 3], px[i]) {
                    (a, _) if a < 60 => ' ',
                    (_, 255) => '*',
                    (a, _) if a < 160 => '+',
                    _ => '#',
                });
            }
            out.push('\n');
        }
        println!("{out}");
        assert!(px.chunks(4).any(|p| p[3] > 200));
    }
}
