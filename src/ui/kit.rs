//! EchoScribe's materials, drawn with Rune primitives: lit glass that casts a shadow away from
//! the light, wells carved into the stage, chrome you grab, and the single ember colour.

use rune::{Color, El, Shadow, Spring, TextStyle, col, el, row, text};

pub fn c(hex: &str) -> Color {
    rune::color::hex(hex).unwrap_or(Color::WHITE)
}

fn themed(pick: fn(&crate::theme::Palette) -> [u8; 3], fallback: &str) -> Color {
    match crate::theme::current() {
        Some(p) => c(&crate::theme::css(pick(&p))),
        None => c(fallback),
    }
}

pub fn stage() -> Color {
    themed(|p| p.stage, "#060607")
}
pub fn ink() -> Color {
    themed(|p| p.ink, "#EDEDEF")
}
pub fn ink2() -> Color {
    c("#A0A0A8")
}
pub fn ink3() -> Color {
    c("#7E7E86")
}
pub fn faint() -> Color {
    c("#5E5E66")
}
/// The light: warm white, or a pale tint of the theme's accent.
pub fn warm() -> Color {
    match crate::theme::current() {
        Some(p) => {
            let m = |a: u8| ((a as u16 + 3 * 255) / 4) as u8;
            c(&crate::theme::css([m(p.accent[0]), m(p.accent[1]), m(p.accent[2])]))
        }
        None => c("#FFECD6"),
    }
}
pub fn ember() -> Color {
    c("#FF6A3D")
}
pub fn ok() -> Color {
    c("#3DD68C")
}
pub fn bad() -> Color {
    c("#FF5A5A")
}
pub fn white(a: f32) -> Color {
    Color::WHITE.alpha(a)
}
pub fn black(a: f32) -> Color {
    Color::BLACK.alpha(a)
}

pub const SNAP: Spring = Spring::new(0.25, 0.0);
pub const MORPH: Spring = Spring::new(0.42, 0.2);
pub const KNOB: Spring = Spring::new(0.38, 0.28);

pub fn display(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).tracking(-size * 0.045)
}
pub fn body() -> TextStyle {
    TextStyle::new(13.5, 400.0)
}
pub fn small() -> TextStyle {
    TextStyle::new(12.0, 400.0)
}
pub fn mono(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).mono()
}

/// The small uppercase mono label above sections.
pub fn label(s: &str) -> El {
    text(s.to_uppercase()).font(TextStyle::new(10.5, 500.0).mono().tracking(1.3)).color(faint())
}

/// Shadow and highlight for a raised surface centred at `at`, lit from `light` (window points).
pub fn lit(e: El, at: [f32; 2], light: [f32; 2], warmth: f32) -> El {
    let (dx, dy) = (at[0] - light[0], at[1] - light[1]);
    let d = (dx * dx + dy * dy).sqrt().max(1.0);
    let k = 0.045;
    let (nx, ny) = (dx / d, dy / d);
    let hl = if warmth > 0.5 { c("#FFAA78") } else { warm() };
    e.box_shadow(Shadow { x: (dx * k).clamp(-34.0, 34.0), y: (dy * k).clamp(-34.0, 34.0) + 6.0, blur: 46.0 + d * 0.03, spread: 0.0, color: black(0.78), inset: false })
        .box_shadow(Shadow { x: (dx * k * 0.3).clamp(-10.0, 10.0), y: (dy * k * 0.3).clamp(-10.0, 10.0) + 2.0, blur: 8.0, spread: 0.0, color: black(0.5), inset: false })
        .box_shadow(Shadow { x: -nx * 1.2, y: -ny * 1.2, blur: 0.0, spread: 0.0, color: hl.alpha(0.16 + 0.14 * warmth), inset: true })
        .radial_gradient([0.5 - nx * 0.45, 0.5 - ny * 0.45], 520.0, [(0.0, hl.alpha(0.07 + 0.05 * warmth)), (0.65, white(0.012)), (1.0, Color::TRANSPARENT)])
}

/// A raised glass panel. `rect` is where it was laid out last frame (from `Cx::window_layout`).
pub fn glass(key: &str, rect: Option<[f32; 4]>, light: [f32; 2], warmth: f32) -> El {
    let at = rect.map(|r| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]).unwrap_or(light);
    let e = col().key(key).radius(22.0).fill(c("#111113").alpha(0.62)).backdrop_blur(22.0).border(1.0, white(0.07)).motion(SNAP);
    lit(e, at, light, warmth)
}

/// Carved into the stage: fields, keys, the dictionary.
pub fn well() -> El {
    el().radius(11.0)
        .fill(c("#09090B"))
        .box_shadow(Shadow { x: 0.0, y: 2.0, blur: 8.0, spread: 0.0, color: black(0.9), inset: true })
        .border(1.0, white(0.05))
}

/// A recessed panel that stacks its children: a sunk card, a quoted transcript.
pub fn sunk() -> El {
    col().radius(14.0)
        .fill(c("#08080A"))
        .box_shadow(Shadow { x: 0.0, y: 3.0, blur: 10.0, spread: 0.0, color: black(0.9), inset: true })
        .border(1.0, white(0.04))
}

fn chrome(highlight: [f32; 2]) -> [(f32, Color); 5] {
    let _ = highlight;
    [(0.0, Color::WHITE), (0.06, c("#E4E6EA")), (0.24, c("#8A8E96")), (0.5, c("#3A3C42")), (0.8, c("#141416"))]
}

/// A chrome sphere whose highlight faces the light.
pub fn orb(size: f32, at: [f32; 2], light: [f32; 2]) -> El {
    let (dx, dy) = (light[0] - at[0], light[1] - at[1]);
    let d = (dx * dx + dy * dy).sqrt().max(1.0);
    let hx = 0.5 + (dx / d) * 0.24;
    let hy = 0.5 + (dy / d) * 0.24;
    el().size(size, size)
        .radius(size / 2.0)
        .fill(c("#0B0B0C"))
        .radial_gradient([hx, hy], size * 0.85, chrome([hx, hy]))
        .box_shadow(Shadow { x: -dx / d * size * 0.12, y: -dy / d * size * 0.12 + size * 0.06, blur: size * 0.35, spread: 0.0, color: black(0.85), inset: false })
        .border(1.0, white(0.08))
}

/// A chrome knob on a lit track. Off: a dark carved track.
pub fn switch<S: 'static>(key: &str, on: bool, label_text: &str, f: impl Fn(&mut S) + 'static) -> El {
    let knob = el()
        .key(format!("{key}-knob"))
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(c("#8E9198"))
        .radial_gradient([0.35, 0.3], 16.0, [(0.0, Color::WHITE), (0.38, c("#C3C6CC")), (1.0, c("#5C5F66"))])
        .shadow(2.0, 4.0, black(0.7))
        .absolute(if on { 19.0 } else { 3.0 }, 3.0)
        .motion(KNOB);
    let track = el()
        .key(key)
        .role("switch")
        .label(label_text)
        .checked(on)
        .focusable(true)
        .size(40.0, 24.0)
        .radius(12.0)
        .fill(if on { warm().alpha(0.92) } else { c("#0A0A0C") })
        .motion(SNAP)
        .on_press(f)
        .child(knob);
    if on {
        track.box_shadow(Shadow { x: 0.0, y: 0.0, blur: 18.0, spread: 0.0, color: warm().alpha(0.38), inset: false })
    } else {
        track.box_shadow(Shadow { x: 0.0, y: 1.0, blur: 4.0, spread: 0.0, color: black(0.9), inset: true }).border(1.0, white(0.07))
    }
}

/// A segmented control: a carved well with the chosen option as a chrome pill.
pub fn seg<S: 'static>(key: &str, options: &[&str], current: &str, pick: impl Fn(&mut S, &str) + Clone + 'static) -> El {
    let mut r = row().key(key).role("radiogroup").gap(2.0).padding(3.0).radius(12.0).fill(c("#09090B")).border(1.0, white(0.05)).focus_group();
    for o in options {
        let on = *o == current;
        let o2 = o.to_string();
        let p = pick.clone();
        let mut b = row()
            .key(format!("{key}-{o}"))
            .role("radio")
            .label(*o)
            .checked(on)
            .h(30.0)
            .px(13.0)
            .center()
            .radius(9.0)
            .motion(SNAP)
            .on_press(move |s: &mut S| p(s, &o2))
            .child(text(*o).font(TextStyle::new(12.5, 500.0)).color(if on { c("#0B0B0C") } else { c("#8F8F97") }));
        if on {
            b = b.fill(c("#E4E6EA")).gradient(Color::WHITE, c("#CFD1D6")).shadow(3.0, 10.0, black(0.6));
        } else {
            b = b.hover(white(0.05));
        }
        r = r.child(b);
    }
    r
}

pub fn button_primary<S: 'static>(key: &str, label_text: &str, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .h(38.0)
        .px(18.0)
        .center()
        .radius(11.0)
        .fill(c("#F2F0EC"))
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 30.0, spread: 0.0, color: warm().alpha(0.22), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: Color::WHITE, inset: true })
        .press_scale(0.96)
        .on_press_tx(f)
        .child(text(label_text).font(TextStyle::new(13.0, 500.0)).color(c("#0B0B0C")))
}

pub fn button<S: 'static>(key: &str, label_text: &str, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .h(36.0)
        .px(14.0)
        .center()
        .radius(10.0)
        .fill(white(0.04))
        .border(1.0, white(0.1))
        .hover(white(0.08))
        .press_scale(0.97)
        .on_press_tx(f)
        .child(text(label_text).font(TextStyle::new(12.5, 500.0)).color(ink()))
}

pub fn danger<S: 'static>(key: &str, label_text: &str, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .h(34.0)
        .px(14.0)
        .center()
        .radius(10.0)
        .fill(bad().alpha(0.06))
        .border(1.0, bad().alpha(0.35))
        .hover(bad().alpha(0.12))
        .on_press_tx(f)
        .child(text(label_text).font(TextStyle::new(12.5, 500.0)).color(c("#FF9A9A")))
}

/// A status light. Off is unlit and sunk in.
pub fn led(color: Option<Color>) -> El {
    match color {
        Some(col) => el().size(8.0, 8.0).radius(4.0).fill(col).shadow(0.0, 10.0, col),
        None => el().size(8.0, 8.0).radius(4.0).fill(c("#1E1E22")).box_shadow(Shadow { x: 0.0, y: 1.0, blur: 2.0, spread: 0.0, color: black(0.9), inset: true }),
    }
}

pub fn keycap(label_text: &str, down: bool, bound: bool) -> El {
    let mut k = row()
        .h(34.0)
        .px(10.0)
        .center()
        .radius(9.0)
        .fill(c("#1E1E21"))
        .gradient(c("#2A2A2E"), c("#18181B"))
        .border(1.0, white(0.09))
        .motion(Spring::new(0.08, 0.0))
        .child(text(label_text).font(TextStyle::new(12.0, 500.0).mono()).color(if bound { warm() } else { ink() }));
    if down {
        k = k.offset(0.0, 3.0).box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: c("#040405"), inset: false }).box_shadow(Shadow {
            x: 0.0,
            y: 0.0,
            blur: 30.0,
            spread: 0.0,
            color: ember().alpha(0.45),
            inset: false,
        });
    } else {
        k = k.box_shadow(Shadow { x: 0.0, y: 3.0, blur: 0.0, spread: 0.0, color: c("#040405"), inset: false }).box_shadow(Shadow { x: 0.0, y: 8.0, blur: 14.0, spread: 0.0, color: black(0.6), inset: false });
        if bound {
            k = k.box_shadow(Shadow { x: 0.0, y: 8.0, blur: 24.0, spread: 0.0, color: warm().alpha(0.18), inset: false });
        }
    }
    k
}

/// One labelled setting row: title, detail, control on the right.
pub fn setting(key: &str, title: &str, detail: &str, control: El) -> El {
    row()
        .key(key)
        .w_full()
        .px(22.0)
        .py(13.0)
        .gap(14.0)
        .items_center()
        .child(col().grow(1.0).gap(2.0).child(text(title).font(body()).color(ink())).child(text(detail).font(small()).color(ink3()).wrap()))
        .child(control)
}

/// A hairline between rows.
pub fn rule() -> El {
    el().h(1.0).w_full().fill(white(0.05))
}

/// A slider: carved track, lit fill, chrome thumb. `t` is 0..1; dragging reports 0..1.
pub fn slider<S: 'static>(key: &str, t: f32, width: f32, set: impl Fn(&mut S, f32) + 'static) -> El {
    let t = t.clamp(0.0, 1.0);
    let thumb = el()
        .size(20.0, 20.0)
        .radius(10.0)
        .fill(c("#8E9198"))
        .radial_gradient([0.35, 0.3], 18.0, [(0.0, Color::WHITE), (0.38, c("#C3C6CC")), (1.0, c("#5C5F66"))])
        .shadow(3.0, 8.0, black(0.7))
        .absolute(t * width - 10.0, -6.0);
    let fill = el().h(8.0).w(t * width).radius(4.0).fill(warm().alpha(0.85)).shadow(0.0, 12.0, warm().alpha(0.35));
    well()
        .key(key)
        .role("slider")
        .focusable(true)
        .size(width, 8.0)
        .radius(4.0)
        .on_drag(move |s: &mut S, d, _tx| set(s, (d.x / width).clamp(0.0, 1.0)))
        .child(fill)
        .child(thumb)
}
