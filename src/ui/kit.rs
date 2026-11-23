//! EchoScribe's materials. One dark graphite stage; cards that sit a step above it; wells cut a
//! step below; real liquid metal (rune-fx) for the things you grab; and ember, the one colour
//! that means "your voice is live".
//!
//! Scale: spacing 4 · 8 · 12 · 16 · 24 · 32 · 48. Radii 7 (segments) · 10 (controls) · 14 (wells)
//! · 18 (cards) · 26 (the stage). Type 10.5 label · 12 small · 13.5 body · 17 card title ·
//! 32 page title.

use rune::{Color, El, Shadow, Spring, TextStyle, col, el, row, text};

use super::fx;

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
    themed(|p| p.stage, "#08080A")
}
pub fn ink() -> Color {
    themed(|p| p.ink, "#F3F2EF")
}
pub fn ink2() -> Color {
    c("#ABAAB2")
}
pub fn ink3() -> Color {
    c("#7F7E88")
}
pub fn faint() -> Color {
    c("#5C5B64")
}
/// The light: warm white, or a pale tint of the theme's accent.
pub fn warm() -> Color {
    match crate::theme::current() {
        Some(p) => {
            let m = |a: u8| ((a as u16 + 3 * 255) / 4) as u8;
            c(&crate::theme::css([m(p.accent[0]), m(p.accent[1]), m(p.accent[2])]))
        }
        None => c("#FFE8D2"),
    }
}
pub fn ember() -> Color {
    c("#FF6A3D")
}
pub fn amber() -> Color {
    c("#FFB45C")
}
pub fn volt() -> Color {
    c("#7FB0FF")
}
pub fn violet() -> Color {
    c("#B39BFF")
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
/// The ink on anything bright (metal, cream, ember).
pub fn on_light() -> Color {
    c("#0B0B0D")
}

pub const SNAP: Spring = Spring::new(0.25, 0.0);
pub const MORPH: Spring = Spring::new(0.42, 0.2);
pub const KNOB: Spring = Spring::new(0.34, 0.3);

pub fn display(size: f32) -> TextStyle {
    TextStyle::new(size, 600.0).tracking(-size * 0.028)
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
    text(s.to_uppercase()).font(TextStyle::new(10.5, 500.0).mono().tracking(1.2)).color(ink3())
}

/// An effect slot that covers its parent: `fx_layer(fx::METAL, [0.0, 0.0, 0.0, 0.0]).radius(10.0)`.
pub fn fx_layer(mark: u32, data: [f32; 4]) -> El {
    rune::effect(mark).effect_data(data).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert()
}

/// A plate: glass that lets the page's light through, lit warm at its top-left corner where a
/// small ember tick sits, like the record light on a deck. Every group in the app is one.
pub fn glass(key: &str, warmth: f32) -> El {
    let rim = if warmth > 0.5 { ember() } else { Color::WHITE };
    col().key(key)
        .radius(22.0)
        .fill(white(0.03))
        .radial_gradient([0.0, 0.0], [420.0, 260.0], [(0.0, ember().alpha(0.1)), (0.5, white(0.035)), (1.0, white(0.012))])
        .border_gradient(1.0, rim.alpha(0.24), white(0.04))
        .box_shadow(Shadow { x: 0.0, y: 18.0, blur: 40.0, spread: 0.0, color: black(0.4), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.1), inset: true })
        .motion(SNAP)
}

/// A page's stage: the dark, lit card its instrument sits in, with the page's colour pooling
/// at the bottom, a slow aurora and film grain. Home's hero is the same thing.
pub fn stage_card(key: &str, tint: Color, hue: f32) -> El {
    col().key(key)
        .w_full()
        .radius(26.0)
        .fill(c("#0B0B0E"))
        .radial_gradient([0.5, 1.0], [640.0, 280.0], [(0.0, tint.alpha(0.13)), (0.6, tint.alpha(0.02)), (1.0, Color::TRANSPARENT)])
        .border(1.0, white(0.07))
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: black(0.55), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.07), inset: true })
        .clip_rounded(26.0)
        .child(fx_layer(fx::AURORA, [hue, 0.05, 0.0, 0.0]).radius(26.0))
        .child(fx_layer(fx::GRAIN, [0.035, 0.0, 0.0, 0.0]).radius(26.0))
}

/// An app's badge: its real logo when this machine has one, its initials when it doesn't.
/// `query` is a window class or the app's name.
pub fn badge(name: &str, query: &str, size: f32) -> El {
    let r = size * 0.28;
    let mut b = row().size(size, size).center().radius(r).fill(c("#16161A")).border_gradient(1.0, white(0.2), white(0.04)).box_shadow(Shadow { x: 0.0, y: size * 0.12, blur: size * 0.3, spread: 0.0, color: black(0.5), inset: false });
    match crate::appicon::image(query).or_else(|| crate::appicon::image(name)) {
        // A logo that wouldn't decode (a broken or unsupported file) shows the monogram instead.
        Some(img) if img.error().is_none() => b = b.child(el().size(size * 0.72, size * 0.72).radius(size * 0.14).pixels(img.pixels())),
        _ => {
            let letters: String = name.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
            b = b.child(text(if letters.is_empty() { "?".to_string() } else { letters }).font(TextStyle::new(size * 0.36, 650.0).tracking(-size * 0.01)).color(ink2()));
        }
    }
    b
}

/// Cut into the stage: fields, keys, the dictionary.
pub fn well() -> El {
    el().radius(12.0)
        .fill(c("#060608"))
        .box_shadow(Shadow { x: 0.0, y: 2.0, blur: 6.0, spread: 0.0, color: black(0.85), inset: true })
        .border(1.0, white(0.06))
}

/// A recessed panel that stacks its children: a sunk card, a quoted transcript.
pub fn sunk() -> El {
    col().radius(18.0)
        .fill(c("#060608"))
        .box_shadow(Shadow { x: 0.0, y: 3.0, blur: 10.0, spread: 0.0, color: black(0.85), inset: true })
        .border(1.0, white(0.05))
}

/// A ball of liquid chrome. It ripples while the pointer moves and settles when it stops.
pub fn orb(size: f32) -> El {
    el().size(size, size)
        .radius(size / 2.0)
        .fill(c("#2A2B30"))
        .box_shadow(Shadow { x: 0.0, y: size * 0.14, blur: size * 0.4, spread: 0.0, color: black(0.7), inset: false })
        .child(fx_layer(fx::METAL, [0.0, 0.0, 0.0, 0.0]).radius(size / 2.0))
}

fn knob(size: f32) -> El {
    el().size(size, size)
        .radius(size / 2.0)
        .fill(c("#B9BBC1"))
        .radial_gradient([0.38, 0.3], size * 0.9, [(0.0, Color::WHITE), (0.45, c("#D5D6DA")), (1.0, c("#74767D"))])
        .box_shadow(Shadow { x: 0.0, y: 2.0, blur: 5.0, spread: 0.0, color: black(0.55), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.9), inset: true })
}

/// The switch is a voice: off, it's a flat line of three dots beside the knob; on, the track
/// lights ember and the dots stand up into a little waveform.
pub fn switch<S: 'static>(key: &str, on: bool, label_text: &str, f: impl Fn(&mut S) + 'static) -> El {
    let (w, h, k) = (52.0, 26.0, 20.0);
    let knob_el = knob(k).key(format!("{key}-knob")).absolute(if on { w - k - 3.0 } else { 3.0 }, 3.0).motion(KNOB);
    let mut wave = row().key(format!("{key}-wave")).h(h).gap(3.0).items_center().absolute(if on { 9.0 } else { 30.0 }, 0.0).motion(KNOB).inert();
    for (i, bh) in [7.0, 14.0, 9.0].into_iter().enumerate() {
        wave = wave.child(el().w(3.0).h(if on { bh } else { 3.0 }).radius(1.5).fill(if on { on_light().alpha(0.75) } else { white(0.2) }).motion(Spring::new(0.22 + i as f32 * 0.06, 0.45)));
    }
    let track = el().key(key).role("switch").label(label_text).checked(on).focusable(true).size(w, h).radius(h / 2.0).motion(SNAP).on_press(f);
    let track = if on {
        track
            .fill(ember())
            .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, c("#FF5A2E")), (1.0, amber())])
            .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 18.0, spread: 0.0, color: ember().alpha(0.45), inset: false })
            .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.3), inset: true })
    } else {
        track.fill(c("#060608")).box_shadow(Shadow { x: 0.0, y: 1.0, blur: 4.0, spread: 0.0, color: black(0.9), inset: true }).border(1.0, white(0.09))
    };
    track.child(wave).child(knob_el)
}

/// A choice among a few words. No trough and no pill of chrome: the options are just words,
/// and the one you chose is lit with an ember dot beside it.
pub fn seg<S: 'static>(key: &str, options: &[&str], current: &str, pick: impl Fn(&mut S, &str) + Clone + 'static) -> El {
    let mut r = row().key(key).role("radiogroup").gap(2.0).flex_wrap().focus_group();
    for o in options {
        let on = *o == current;
        let o2 = o.to_string();
        let p = pick.clone();
        let k = format!("{key}-{o}");
        let k2 = k.clone();
        let mut b = row()
            .key(k.clone())
            .role("radio")
            .label(*o)
            .checked(on)
            .h(30.0)
            .pl(if on { 10.0 } else { 11.0 })
            .pr(12.0)
            .gap(7.0)
            .items_center()
            .radius(15.0)
            .motion(SNAP)
            .press_scale(0.94)
            .on_press(move |s: &mut S| {
                fx::touch(&k2);
                p(s, &o2)
            });
        if on {
            b = b.fill(white(0.075)).border_gradient(1.0, white(0.2), white(0.04)).child(el().size(6.0, 6.0).radius(3.0).fill(ember()).shadow(0.0, 8.0, ember().alpha(0.9)).transition(rune::Transition::scale(0.2)));
            if fx::touched(&k) {
                b = b.child(fx_layer(fx::TOUCH, [fx::EMBER, 1.0, 0.0, 0.0]).effect_bleed(30.0).radius(15.0));
            }
        } else {
            b = b.hover(white(0.045));
        }
        r = r.child(b.child(text(*o).font(TextStyle::new(13.0, if on { 600.0 } else { 450.0 })).color(if on { ink() } else { ink3() })));
    }
    r
}

/// A page's chapters, as stops on a wire: the same chrome balls as the signal chain on Home.
/// The one you're on turns gold and glows; pressing another sends a ripple through it.
pub fn stops<S: 'static>(key: &str, options: &[&str], current: &str, pick: impl Fn(&mut S, &str) + Clone + 'static) -> El {
    let step = 124.0;
    let n = options.len() as f32;
    let mut r = row().key(key).role("tablist").w(step * n).items_start().focus_group();
    r = r.child(el().pin(Some(step / 2.0), Some(18.0), Some(step / 2.0), None).h(2.0).radius(1.0).fill(white(0.09)).inert());
    for (i, o) in options.iter().enumerate() {
        let on = *o == current;
        let o2 = o.to_string();
        let p = pick.clone();
        let k = format!("{key}-{o}");
        let k2 = k.clone();
        let mut ball = el()
            .size(38.0, 38.0)
            .radius(19.0)
            .fill(c("#2A2B30"))
            .box_shadow(Shadow { x: 0.0, y: 6.0, blur: 14.0, spread: 0.0, color: black(0.6), inset: false })
            .box_shadow(Shadow { x: 0.0, y: 0.0, blur: if on { 26.0 } else { 0.0 }, spread: 0.0, color: amber().alpha(if on { 0.55 } else { 0.0 }), inset: false })
            .motion(MORPH)
            .child(fx_layer(fx::METAL, [if on { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]).radius(19.0))
            .child(row().pin(Some(7.0), Some(7.0), Some(7.0), Some(7.0)).center().radius(12.0).fill(c("#0C0C0F")).child(text(format!("{}", i + 1)).font(TextStyle::new(11.5, 600.0).mono()).color(if on { amber() } else { ink3() })));
        if fx::touched(&k) {
            ball = ball.child(fx_layer(fx::TOUCH, [fx::EMBER, 1.0, 0.0, 0.0]).effect_bleed(40.0).radius(19.0));
        }
        r = r.child(
            col()
                .key(k)
                .role("tab")
                .label(*o)
                .checked(on)
                .w(step)
                .items_center()
                .gap(10.0)
                .press_scale(0.93)
                .on_press(move |s: &mut S| {
                    fx::touch(&k2);
                    p(s, &o2)
                })
                .child(ball)
                .child(text(*o).font(TextStyle::new(13.0, if on { 600.0 } else { 450.0 })).color(if on { ink() } else { ink3() })),
        );
    }
    r
}

/// The one button a surface wants pressed: liquid chrome.
pub fn button_primary<S: 'static>(key: &str, label_text: &str, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .h(36.0)
        .px(16.0)
        .center()
        .radius(10.0)
        .fill(c("#DAD9D5"))
        .box_shadow(Shadow { x: 0.0, y: 6.0, blur: 18.0, spread: 0.0, color: black(0.5), inset: false })
        .press_scale(0.96)
        .on_press_tx(f)
        .child(fx_layer(fx::METAL, [0.0, 0.0, 0.0, 0.0]).radius(10.0))
        // A pale face over the metal, so the label always reads; the chrome shows as its bezel.
        .child(el().pin(Some(2.0), Some(2.0), Some(2.0), Some(2.0)).radius(8.0).fill(c("#EDEBE6").alpha(0.9)).gradient(white(0.95), c("#D8D6D1").alpha(0.86)).inert())
        .child(text(label_text).font(TextStyle::new(13.0, 600.0)).color(on_light()))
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
        .fill(white(0.05))
        .border(1.0, white(0.09))
        .hover(white(0.09))
        .press_scale(0.97)
        .on_press_tx(f)
        .child(text(label_text).font(TextStyle::new(13.0, 500.0)).color(ink()))
}

pub fn danger<S: 'static>(key: &str, label_text: &str, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(label_text)
        .focusable(true)
        .h(36.0)
        .px(14.0)
        .center()
        .radius(10.0)
        .fill(bad().alpha(0.07))
        .border(1.0, bad().alpha(0.32))
        .hover(bad().alpha(0.14))
        .press_scale(0.97)
        .on_press_tx(f)
        .child(text(label_text).font(TextStyle::new(13.0, 500.0)).color(c("#FF9A9A")))
}

/// A status light. Off is unlit and sunk in.
pub fn led(color: Option<Color>) -> El {
    match color {
        Some(col) => el().size(8.0, 8.0).radius(4.0).fill(col).shadow(0.0, 10.0, col.alpha(0.8)),
        None => el().size(8.0, 8.0).radius(4.0).fill(c("#1F1F24")).box_shadow(Shadow { x: 0.0, y: 1.0, blur: 2.0, spread: 0.0, color: black(0.9), inset: true }),
    }
}

pub fn keycap(label_text: &str, down: bool, bound: bool) -> El {
    let mut k = row()
        .h(32.0)
        .px(10.0)
        .center()
        .radius(8.0)
        .fill(c("#1D1D21"))
        .gradient(c("#2B2B30"), c("#19191C"))
        .border(1.0, white(0.09))
        .motion(Spring::new(0.08, 0.0))
        .child(fx_layer(fx::PLASTIC, [if down { 1.0 } else { 0.0 }, 0.45, -0.3, 0.0]).radius(8.0))
        .child(text(label_text).font(TextStyle::new(11.5, 600.0).mono()).color(if down { on_light() } else if bound { amber() } else { ink() }));
    if down {
        k = k.offset(0.0, 3.0).box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: c("#040405"), inset: false }).box_shadow(Shadow { x: 0.0, y: 0.0, blur: 28.0, spread: 0.0, color: ember().alpha(0.5), inset: false });
    } else {
        k = k.box_shadow(Shadow { x: 0.0, y: 3.0, blur: 0.0, spread: 0.0, color: c("#040405"), inset: false }).box_shadow(Shadow { x: 0.0, y: 7.0, blur: 12.0, spread: 0.0, color: black(0.5), inset: false });
        if bound {
            k = k.box_shadow(Shadow { x: 0.0, y: 8.0, blur: 22.0, spread: 0.0, color: ember().alpha(0.22), inset: false });
        }
    }
    k
}

/// "1 word", "2 words": a count and its noun, with thousands grouped ("12,480 words").
pub fn count(n: usize, one: &str, many: &str) -> String {
    let digits = n.to_string();
    let grouped: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    format!("{} {}", grouped.join(","), if n == 1 { one } else { many })
}

/// An action's shortcut as keycaps, its last key lit (the one you press or hold), or a quiet
/// "no key" when the user cleared it. Follows whatever was set on the Hotkeys page.
pub fn chord(cfg: &crate::config::Config, id: &str, down: bool) -> El {
    let caps = crate::hypr::caps(&crate::hypr::combo(cfg, id));
    if caps.is_empty() {
        return text("no key").font(mono(11.0)).color(faint());
    }
    let n = caps.len();
    let mut r = row().gap(4.0).items_center();
    for (i, k) in caps.iter().enumerate() {
        r = r.child(keycap(k, down, i + 1 == n));
    }
    r
}

thread_local! {
    static CUES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Call at the top of a page's view, so its cues arrive one after another.
pub fn cue_reset() {
    CUES.with(|c| c.set(0));
}

/// A cue on the page's timeline: the section's name sits in the left margin, a tick marks it
/// on the line that runs down the page, and its content takes the rest of the width. Stack
/// cues with no gap and the line is continuous, like a transcript's.
pub fn cue(name: &str, body: El) -> El {
    let n = CUES.with(|c| {
        let n = c.get();
        c.set(n + 1);
        n
    });
    row()
        .key(format!("cue-{name}"))
        .w_full()
        .items_stretch()
        .transition(rune::Transition::offset(0.0, 18.0))
        .enter_delay(n as f32 * 0.06)
        .child(col().w(128.0).items_end().pr(18.0).pt(2.0).child(text(name.to_uppercase()).font(TextStyle::new(10.5, 600.0).mono().tracking(1.2)).color(ink2()).wrap()))
        .child(
            el().w(1.0).fill(white(0.09)).child(
                el().size(9.0, 9.0)
                    .radius(2.0)
                    .rotate(std::f32::consts::FRAC_PI_4)
                    .fill(ember())
                    .shadow(0.0, 10.0, ember().alpha(0.9))
                    .absolute(-4.0, 3.0)
                    .looping(rune::LoopSpec::opacity(2.6, n as f64 * 0.35, 0.45, 1.0)),
            ),
        )
        .child(col().grow(1.0).min_w(0.0).pl(26.0).pb(44.0).child(body))
}

/// The little voice at the start of a line: three bars standing (and breathing) when it's on,
/// three dots flat when it's muted.
pub fn voice(key: &str, on: bool) -> El {
    let mut w = row().key(format!("{key}-voice")).w(18.0).h(18.0).gap(3.0).items_center().justify_center();
    for (i, bh) in [8.0, 16.0, 11.0].into_iter().enumerate() {
        let mut bar = el().w(3.0).h(if on { bh } else { 3.0 }).radius(1.5).fill(if on { ember() } else { white(0.22) }).motion(Spring::new(0.24 + i as f32 * 0.08, 0.55));
        if on {
            bar = bar.shadow(0.0, 8.0, ember().alpha(0.7)).looping(rune::LoopSpec::opacity(1.5 + i as f64 * 0.35, i as f64 * 0.3, 0.5, 1.0));
        }
        w = w.child(bar);
    }
    w
}

/// A line you can mute. There's no box: just its voice and its words. The whole line is the
/// switch. On, the words are bright and the voice stands up; off, both go quiet. Pressing it
/// sends a ripple down the line, with sparks when it comes on.
pub fn line<S: 'static>(key: &str, title: &str, detail: &str, on: bool, f: impl Fn(&mut S) + 'static) -> El {
    let k2 = key.to_string();
    let mut l = row()
        .key(key)
        .role("switch")
        .label(title)
        .checked(on)
        .focusable(true)
        .grow(1.0)
        .min_w(300.0)
        .px(12.0)
        .py(11.0)
        .gap(14.0)
        .items_start()
        .radius(14.0)
        .hover(white(0.035))
        .press_scale(0.98)
        .on_press(move |s: &mut S| {
            fx::touch(&k2);
            f(s)
        });
    if fx::touched(key) {
        l = l.child(fx_layer(fx::TOUCH, [fx::EMBER, 0.0, 0.0, 0.0]).radius(14.0));
        if on {
            l = l.child(rune::effect(fx::TOUCH).effect_data([fx::EMBER, 1.0, 0.0, 0.0]).effect_bleed(30.0).size(18.0, 18.0).absolute(12.0, 11.0).inert());
        }
    }
    l.child(voice(key, on).mt(1.0)).child(
        col().grow(1.0).min_w(0.0).gap(3.0).child(text(title).font(TextStyle::new(14.0, if on { 600.0 } else { 500.0 }).tracking(-0.1)).color(if on { ink() } else { ink3() })).child(text(detail).font(small()).color(if on { ink2() } else { faint() }).wrap()),
    )
}

/// A line with something to set: its name and what it does on the left, the choice on the
/// right. No box either.
pub fn setting(key: &str, title: &str, detail: &str, control: El) -> El {
    row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(11.0)
        .gap(18.0)
        .items_center()
        .flex_wrap()
        .radius(14.0)
        .child(el().size(18.0, 18.0).child(el().size(6.0, 6.0).radius(1.5).rotate(std::f32::consts::FRAC_PI_4).fill(white(0.22)).absolute(6.0, 6.0)))
        .child(col().grow(1.0).min_w(220.0).gap(3.0).child(text(title).font(TextStyle::new(14.0, 600.0).tracking(-0.1)).color(ink())).child(text(detail).font(small()).color(ink3()).wrap()))
        .child(control)
}

/// The line between rows: it starts warm at the plate's lit edge and runs out to nothing.
pub fn rule() -> El {
    el().h(1.0).w_full().fill(Color::TRANSPARENT).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, ember().alpha(0.28)), (0.12, white(0.07)), (0.8, white(0.04)), (1.0, Color::TRANSPARENT)])
}

/// A slider: cut track, ember fill, chrome thumb. `t` is 0..1; dragging reports 0..1.
pub fn slider<S: 'static>(key: &str, t: f32, width: f32, set: impl Fn(&mut S, f32) + 'static) -> El {
    let t = t.clamp(0.0, 1.0);
    let thumb = knob(18.0).absolute(t * width - 9.0, -6.0);
    let fill = el().h(6.0).w(t * width).radius(3.0).fill(ember()).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, c("#FF5A2E")), (1.0, amber())]).shadow(0.0, 10.0, ember().alpha(0.35));
    well()
        .key(key)
        .role("slider")
        .focusable(true)
        .size(width, 6.0)
        .radius(3.0)
        .on_drag(move |s: &mut S, d, _tx| set(s, (d.x / width).clamp(0.0, 1.0)))
        .child(fill)
        .child(thumb)
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn counts_read_like_a_person_wrote_them() {
        assert_eq!(count(0, "word", "words"), "0 words");
        assert_eq!(count(1, "word", "words"), "1 word");
        assert_eq!(count(2, "dictation", "dictations"), "2 dictations");
        assert_eq!(count(12_480, "word", "words"), "12,480 words");
        assert_eq!(count(1_000_000, "word", "words"), "1,000,000 words");
    }
}
