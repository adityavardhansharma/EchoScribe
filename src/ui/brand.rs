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

/// The wordmark: the glyph and the name.
pub fn lockup(size: f32) -> El {
    rune::row()
        .gap(size * 0.45)
        .items_center()
        .child(mark(size, ink(), true))
        .child(rune::text("EchoScribe").font(rune::TextStyle::new(size * 0.78, 600.0).tracking(-0.3)).color(ink()))
}

/// Home's instrument: the mark at full size, alive.
pub fn hero(s: &Ui, light: [f32; 2], at: [f32; 2]) -> El {
    let listening = s.listening();
    let working = matches!(s.phase, Phase::Transcribing { .. } | Phase::Cleaning { .. } | Phase::Working { .. });
    let (w, h) = (128.0, 196.0);
    // The capsule: dark glass lit from wherever the cursor (the light) is.
    let (dx, dy) = (light[0] - at[0], light[1] - at[1]);
    let d = (dx * dx + dy * dy).sqrt().max(1.0);
    let (hx, hy) = (0.5 + dx / d * 0.3, 0.42 + dy / d * 0.25);
    let mut capsule = el()
        .key("orb")
        .role("button")
        .label(if listening { "Send" } else { "Dictate" })
        .focusable(true)
        .size(w, h)
        .radius(w / 2.0)
        .fill(c("#0C0C0E"))
        .radial_gradient([hx, hy], h * 0.9, [(0.0, white(0.10)), (0.35, white(0.03)), (1.0, Color::TRANSPARENT)])
        .border(1.5, if listening { ember().alpha(0.85) } else { white(0.14) })
        .box_shadow(rune::Shadow { x: -dx / d * 18.0, y: -dy / d * 18.0 + 14.0, blur: 48.0, spread: 0.0, color: black(0.85), inset: false })
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.16), inset: true })
        .clip_rounded(w / 2.0)
        .motion(MORPH)
        .press_scale(0.97)
        .on_press(|s: &mut Ui| {
            if s.listening() {
                s.send(Cmd::Stop)
            } else {
                s.send(Cmd::Start { model: None, slot: None })
            }
        });
    if listening {
        capsule = capsule.radial_gradient([0.5, 1.0], h, [(0.0, ember().alpha(0.45)), (0.55, ember().alpha(0.12)), (1.0, Color::TRANSPARENT)]);
    }
    // The waveform inside: your live levels while listening, the mark's three bars at rest.
    let n = if listening { 7 } else { 3 };
    let levels: Vec<f32> = if listening {
        s.levels.iter().rev().take(n).copied().collect()
    } else {
        vec![0.32, 0.62, 0.44]
    };
    let mut bars = rune::row().gap(9.0).items_center().h(h * 0.62);
    for (i, l) in levels.iter().enumerate() {
        let bh = (14.0 + l * (h * 0.5)).min(h * 0.6);
        let mut b = el().w(if listening { 9.0 } else { 14.0 }).h(bh).radius(7.0).motion(rune::Spring::new(0.12 + i as f32 * 0.01, 0.15));
        b = if listening {
            b.fill(ember()).linear_gradient(90.0, [(0.0, c("#FFF1E4")), (0.5, c("#FFB27A")), (1.0, ember())])
        } else if working {
            b.fill(c("#DCE6FF").alpha(0.85))
        } else {
            b.fill(ink().alpha(0.85))
        };
        bars = bars.child(b);
    }
    let capsule = capsule.child(rune::row().w_full().h_full().center().child(bars));
    // The ember above: hot while listening.
    let spark = el()
        .size(16.0, 16.0)
        .radius(3.0)
        .rotate(std::f32::consts::FRAC_PI_4)
        .fill(if listening { c("#FFE2C8") } else { ember() })
        .shadow(0.0, if listening { 34.0 } else { 18.0 }, ember().alpha(if listening { 0.9 } else { 0.55 }))
        .motion(MORPH);
    // The cradle and stand.
    let stroke = 7.0;
    let cradle = el().size(w + 52.0, 46.0).clip_rounded(0.0).child(el().size(w + 52.0, w + 52.0).radius((w + 52.0) / 2.0).border(stroke, white(0.16)).absolute(0.0, -(w + 52.0) + 46.0));
    let stand = rune::col().items_center().child(el().size(stroke, 26.0).fill(white(0.16))).child(el().size(76.0, stroke).radius(stroke / 2.0).fill(white(0.16)));

    // Effect slots: the aura and fire under the capsule, the arc and sparks over it.
    let slot = |mark: u32, bleed: f32| effect(mark).effect_bleed(bleed).size(w, h).radius(w / 2.0).absolute(26.0, 30.0).inert();
    // Fire bleeds at most 100 pt: it stays clear of the cards above.
    el().key("orb-box")
        .size(w + 52.0, h + 120.0)
        .mt(56.0)
        .self_center()
        .child(slot(fx::GLOW, 80.0))
        .child(slot(fx::FIRE, 100.0))
        .child(rune::col().items_center().absolute(0.0, 0.0).w(w + 52.0).child(spark.mt(4.0)).child(el().h(10.0)).child(capsule).child(cradle.mt(-30.0)).child(stand))
        .child(slot(fx::ARC, 24.0))
        .child(slot(fx::SPARK, 60.0))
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
