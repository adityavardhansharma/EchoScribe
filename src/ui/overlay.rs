//! The capsule at the edge of the screen: a layer-shell overlay that never takes focus. Dark
//! glass in a liquid-metal bezel, in one of four skins: Inferno (flames rise with your voice),
//! Storm (lightning crawls its edge), Aurora (a flowing halo) or Minimal (just the light). It
//! charges blue while the words are worked on and throws sparks when they land. A small chip above it says where the words
//! are going (app · personality) or what mode you're in (editing a selection, writing,
//! hands-free).

use rune::{Color, Cx, El, Shadow, Spring, TextStyle, col, el, row, text};

use super::fx;
use super::kit::*;
use crate::config;
use crate::engine::{Mode, Phase};

pub const SIZE: (f32, f32) = (640.0, 160.0);

#[derive(Clone)]
pub struct OverlayState {
    pub phase: Phase,
    pub levels: Vec<f32>,
    pub secs: f32,
    pub prefs: config::Overlay,
    pub shown: bool,
    /// Live words from streaming transcription.
    pub live: String,
    /// When the last words landed (the spark burst).
    pub landed_at: Option<std::time::Instant>,
    /// The shortcuts its hints name: talk, pause, retry.
    pub keys: [String; 3],
}

/// The shortcuts the capsule mentions, as the user set them.
pub fn keys_of(cfg: &config::Config) -> [String; 3] {
    ["dictate", "pause", "retry"].map(|id| crate::hypr::pretty(cfg, id))
}

impl Default for OverlayState {
    fn default() -> Self {
        OverlayState { phase: Phase::Idle, levels: vec![0.0; 22], secs: 0.0, prefs: config::Overlay::default(), shown: false, live: String::new(), landed_at: None, keys: keys_of(&config::Config::default()) }
    }
}

impl OverlayState {
    pub fn push_level(&mut self, level: f32, secs: f32) {
        self.levels.remove(0);
        self.levels.push(level);
        self.secs = secs;
    }
}

fn short(m: &str) -> String {
    crate::providers::model_of(m).to_string()
}

/// The last `n` characters, cut at a word.
fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_string();
    }
    let t: String = s.chars().skip(count - n).collect();
    format!("…{}", t.split_once(' ').map(|(_, r)| r).unwrap_or(&t))
}

fn chip(label_text: String, color: Color) -> El {
    row()
        .key("chip")
        .h(24.0)
        .pl(9.0)
        .pr(11.0)
        .gap(7.0)
        .items_center()
        .radius(12.0)
        .fill(c("#0C0C0F").alpha(0.86))
        .border(1.0, color.alpha(0.32))
        .box_shadow(Shadow { x: 0.0, y: 6.0, blur: 16.0, spread: 0.0, color: black(0.5), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: white(0.08), inset: true })
        .transition(rune::Transition::offset(0.0, 6.0))
        .child(el().size(5.0, 5.0).radius(2.5).fill(color).shadow(0.0, 8.0, color))
        .child(text(label_text).font(TextStyle::new(11.0, 500.0)).color(ink2()).max_lines(1))
}

/// A skin: the colour of your voice and what the capsule does with it.
struct Skin {
    hue: f32,
    color: Color,
    pale: Color,
    /// Bezel metal while listening (see `fx::METAL`).
    metal: f32,
}

fn skin(name: &str) -> Skin {
    match name {
        "Storm" => Skin { hue: fx::VOLT, color: volt(), pale: c("#E4EEFF"), metal: 2.0 },
        "Aurora" => Skin { hue: fx::VIOLET, color: violet(), pale: c("#EFE9FF"), metal: 0.0 },
        "Minimal" => Skin { hue: fx::CREAM, color: warm(), pale: c("#FFF3E6"), metal: 2.0 },
        _ => Skin { hue: fx::EMBER, color: ember(), pale: c("#FFE9DC"), metal: 1.0 },
    }
}

fn wave(s: &OverlayState, sk: &Skin, count: usize) -> El {
    let levels = &s.levels[s.levels.len().saturating_sub(count)..];
    match s.prefs.wave.as_str() {
        "Dot only" => text("Listening").font(TextStyle::new(12.5, 500.0)).color(sk.pale),
        "Line" => {
            let mut line = row().w(count as f32 * 5.5).h(22.0).items_center();
            for l in levels {
                line = line.child(el().grow(1.0).h(1.6 + l * 9.0).radius(1.0).fill(sk.pale).motion(SNAP));
            }
            line
        }
        _ => {
            let mut bars = row().h(26.0).items_center().gap(3.0);
            for l in levels {
                bars = bars.child(el().w(2.5).h(3.0 + l * 21.0).radius(1.25).fill(sk.pale).linear_gradient(0.0, [(0.0, sk.color), (0.5, sk.pale), (1.0, sk.color)]).motion(Spring::new(0.12, 0.0)));
            }
            bars
        }
    }
}

/// The capsule and its light, without the overlay's full-surface wrapper. The settings page
/// draws this as its preview.
pub fn view_inner(s: &OverlayState) -> El {
    let p = &s.prefs;
    let sk = skin(&p.skin);
    let minimal = p.skin == "Minimal";
    let (scale, h) = match p.size.as_str() {
        "Compact" => (0.85, 36.0),
        "Large" => (1.2, 50.0),
        _ => (1.0, 42.0),
    };
    let top = p.position == "Top";
    let level = s.levels.last().copied().unwrap_or(0.0);
    // (spill of light on the screen, the state's colour and hue, capsule width)
    let (spill, tint, th, w): (Color, Color, f32, f32) = match &s.phase {
        Phase::Idle => (Color::TRANSPARENT, white(0.3), fx::CREAM, 10.0),
        Phase::Listening { near_cap, mode, .. } => {
            let (col, hue) = if matches!(mode, Mode::Dictate | Mode::Note | Mode::Long) { (sk.color, sk.hue) } else { (violet(), fx::VIOLET) };
            let width = if !s.live.is_empty() { 480.0 } else if *near_cap { 276.0 } else { 252.0 };
            (col.alpha(if minimal { 0.16 } else { 0.3 + level * 0.14 }), col, hue, width)
        }
        Phase::Transcribing { .. } => (volt().alpha(0.14), volt(), fx::VOLT, 214.0),
        Phase::Cleaning { .. } => (volt().alpha(0.14), volt(), fx::VOLT, 300.0),
        Phase::Working { .. } => (violet().alpha(0.16), violet(), fx::VIOLET, 380.0),
        Phase::Done { .. } => (ok().alpha(0.16), ok(), fx::MINT, if p.show_result { 340.0 } else { 120.0 }),
        Phase::Notice(_) => (warm().alpha(0.1), warm(), fx::CREAM, 300.0),
        Phase::Error(_) => (bad().alpha(0.2), bad(), fx::RED, 340.0),
    };
    let w = w * scale;
    let mut inner = row().h_full().w_full().px(16.0).gap(10.0).items_center().justify_center();
    let mut above: Option<El> = None;
    let dots = |col: Color| row().gap(3.0).children((0..3).map(move |i| el().size(4.0, 4.0).radius(2.0).fill(col).looping(rune::LoopSpec::opacity(1.0, i as f64 * 0.18, 0.25, 1.0))));
    match &s.phase {
        Phase::Idle => {}
        Phase::Listening { near_cap, mode, app, persona, locked, paused, code, phone, .. } => {
            let via = if *phone { " · phone mic" } else { "" };
            let code_tag = if *code { " · code" } else { "" };
            above = Some(match (mode, locked) {
                _ if *paused => chip(if s.keys[1] == "no key" { "Paused".into() } else { format!("Paused · {} resumes", s.keys[1]) }, warm()),
                (Mode::Dictate, true) => chip(format!("Hands-free{via}{code_tag} · tap {} to send", s.keys[0]), sk.color),
                (Mode::Command(n), _) => chip(format!("Editing selection · {n} words · say what to change"), violet()),
                (Mode::Write, _) => chip("Write · say what you want written".into(), violet()),
                (Mode::Note, _) => chip("Note · into your scratchpad".into(), sk.color),
                (Mode::Long, _) => chip("Recording · press again to stop · summary after".into(), sk.color),
                (Mode::Template(id), _) => chip(format!("Template · {id}"), violet()),
                _ => chip(format!("{app} · {persona}{code_tag}{via}"), sk.color),
            });
            inner = inner.child(el().size(8.0, 8.0).radius(4.0).fill(tint).shadow(0.0, 14.0, tint).looping(rune::LoopSpec::opacity(1.4, 0.0, 0.55, 1.0)));
            if s.live.is_empty() {
                inner = inner.child(row().grow(1.0).justify_center().child(wave(s, &sk, 22)));
            } else {
                inner = inner.child(wave(s, &sk, 6)).child(text(tail(&s.live, 58)).font(TextStyle::new(12.5, 400.0)).color(sk.pale).max_lines(1).grow(1.0).min_w(0.0));
            }
            let secs = s.secs as u32;
            inner = inner.child(text(format!("{}:{:02}", secs / 60, secs % 60)).font(TextStyle::new(11.5, 500.0).mono().features("'tnum' 1")).color(if *near_cap { c("#FF8C64") } else { ink() }));
        }
        Phase::Transcribing { model } => {
            inner = inner.child(dots(volt())).child(text("Transcribing").font(TextStyle::new(12.5, 500.0)).color(ink())).child(text(short(model)).font(mono(11.0)).color(ink3()));
        }
        Phase::Cleaning { engine, persona } => {
            above = Some(chip(persona.clone(), volt()));
            inner = inner.child(dots(volt())).child(text("Cleaning up").font(TextStyle::new(12.5, 500.0)).color(ink())).child(text(short(engine)).font(mono(11.0)).color(ink3()).max_lines(1));
        }
        Phase::Working { title, detail } => {
            inner = inner.child(dots(violet())).child(text(title.clone()).font(TextStyle::new(12.5, 500.0)).color(ink())).child(text(detail.clone()).font(TextStyle::new(11.5, 400.0)).color(ink3()).max_lines(1).grow(1.0).min_w(0.0));
        }
        Phase::Done { text: t, latency_ms, copied, app, unsure, .. } => {
            if !unsure.is_empty() {
                above = Some(chip(format!("Check: {}", unsure.join(", ")), warm()));
            }
            inner = inner.child(row().size(18.0, 18.0).center().radius(9.0).fill(ok()).shadow(0.0, 12.0, ok().alpha(0.7)).child(text("✓").font(TextStyle::new(11.0, 700.0)).color(on_light())));
            if p.show_result {
                inner = inner.child(text(if *copied { "Copied · press Ctrl V".to_string() } else { t.clone() }).font(TextStyle::new(12.5, 400.0)).color(ink()).max_lines(1).grow(1.0).min_w(0.0));
                inner = inner.child(text(format!("{app} · {:.2} s", *latency_ms as f32 / 1000.0)).font(mono(11.0)).color(ink3()));
            }
        }
        Phase::Notice(n) => {
            inner = inner.child(text(n.clone()).font(TextStyle::new(12.5, 500.0)).color(warm()).max_lines(1));
        }
        Phase::Error(e) => {
            inner = inner.child(el().size(8.0, 8.0).radius(4.0).fill(bad()).shadow(0.0, 12.0, bad())).child(text(e.clone()).font(TextStyle::new(12.5, 400.0)).color(ink()).max_lines(1).grow(1.0).min_w(0.0));
            if !e.contains("password") && !e.contains("Select some text") {
                above = Some(chip(if s.keys[2] == "no key" { "Audio kept · retry from Home".into() } else { format!("Audio kept · {} retries", s.keys[2]) }, bad()));
            }
        }
    }
    let idle = matches!(s.phase, Phase::Idle);
    let listening = matches!(s.phase, Phase::Listening { paused: false, .. });
    let working = matches!(s.phase, Phase::Transcribing { .. } | Phase::Cleaning { .. } | Phase::Working { .. });
    let ch = if idle { 10.0 } else { h };
    let body = row()
        .key("capsule")
        .w(w)
        .h(ch)
        .radius(ch / 2.0)
        .fill(c("#09090B").alpha(if idle { 0.85 } else { 0.9 }))
        .gradient(c("#17171B").alpha(0.9), c("#08080A").alpha(0.92))
        .border(1.0, if idle { white(0.14) } else { tint.alpha(0.22) })
        .box_shadow(Shadow { x: 0.0, y: 14.0, blur: 40.0, spread: 0.0, color: black(0.6), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 36.0, spread: 0.0, color: if idle { Color::TRANSPARENT } else { tint.alpha(0.3) }, inset: false })
        .clip_rounded(h / 2.0)
        .motion(MORPH)
        .opacity(if idle && !p.resting_dot { 0.0 } else { 1.0 })
        .child(inner);
    let light = el()
        .key("spill")
        .w_full()
        .h_full()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radial_gradient([0.5, if top { -0.05 } else { 1.05 }], [w * 1.25 + 80.0, 120.0], [(0.0, spill), (0.5, spill.alpha(spill.a * 0.25)), (1.0, Color::TRANSPARENT)])
        .motion(MORPH)
        .inert();

    // Real effects (rune-fx, see `fx`) at slots the size of the capsule. Under it: the light
    // and the fire. Over it: the metal bezel, the charge, and the landing.
    let slot = |mark: u32, data: [f32; 4], bleed: f32| rune::effect(mark).effect_data(data).effect_bleed(bleed).size(w, ch).radius(ch / 2.0).absolute(0.0, 0.0).inert();
    let mut cap = el().size(w, ch).motion(MORPH);
    if listening && !minimal {
        cap = cap.child(match p.skin.as_str() {
            "Aurora" => slot(fx::GLOW, [2.0, th, 0.4 + level * 0.6, 18.0 + level * 14.0], 70.0),
            _ => slot(fx::GLOW, [1.0, th, level, 16.0], 60.0),
        });
        if p.skin == "Inferno" {
            cap = cap.child(slot(fx::FIRE, [level, fx::EMBER, if top { 30.0 } else { 78.0 }, 14.0], 100.0));
        }
    } else if matches!(s.phase, Phase::Error(_)) {
        cap = cap.child(slot(fx::BEAT, [1.0, fx::RED, 0.7, 24.0], 50.0));
    } else if working && !minimal {
        cap = cap.child(slot(fx::BEAT, [0.0, th, 0.55, 26.0], 50.0));
    }
    cap = cap.child(body.absolute(0.0, 0.0));
    if !idle && !minimal {
        // The bezel: a thin tube of liquid metal in the skin's alloy.
        let alloy = if listening { sk.metal } else if working { 0.0 } else { 2.0 };
        cap = cap.child(slot(fx::METAL, [alloy, 2.0, 1.0, 0.0], 0.0));
    }
    if listening && p.skin == "Storm" {
        cap = cap.child(slot(fx::BOLT, [1.0, fx::VOLT, level, 0.0], 44.0));
    }
    if listening && p.skin == "Aurora" {
        cap = cap.child(slot(fx::AURORA, [fx::VIOLET, 0.5 + level * 0.4, 1.0, 0.0], 0.0));
    }
    if working {
        cap = cap.child(slot(fx::SHIMMER, [0.2, 1.4, th, 0.0], 0.0));
        if !minimal {
            cap = cap.child(slot(fx::BOLT, [0.0, th, 0.7, 0.0], 24.0));
        }
    }
    if !minimal {
        cap = cap.child(slot(fx::RING, [fx::MINT, 0.0, 0.0, 0.0], 0.0)).child(slot(fx::SPARK, [fx::MINT, 18.0, 6.0, 0.0], 50.0));
    }
    let mut stack = col().items_center().gap(8.0);
    if top {
        stack = stack.child(cap);
        if let Some(a) = above {
            stack = stack.child(a);
        }
    } else {
        if let Some(a) = above {
            stack = stack.child(a);
        }
        stack = stack.child(cap);
    }
    let lane = col().w_full().h_full().items_center();
    let lane = if top { lane.justify_start().pt(16.0) } else { lane.justify_end().pb(16.0) };
    el().key("ov").w_full().h_full().child(light).child(lane.child(stack))
}

pub fn view(s: &OverlayState, cx: &mut Cx<OverlayState>) -> El {
    if s.prefs.position.is_empty() {
        cx.reduced_motion(false);
    }
    view_inner(s).w_full().h_full()
}

/// What the overlay's effects need besides each slot's own data.
pub fn mood(s: &OverlayState) -> fx::Mood {
    fx::Mood { landed: fx::since(s.landed_at), calm: false, stir: !matches!(s.phase, Phase::Idle) }
}

#[cfg(test)]
mod tests {
    use super::keys_of;
    use crate::config::Config;

    #[test]
    fn the_capsule_names_the_keys_you_set() {
        let mut cfg = Config::default();
        assert_eq!(keys_of(&cfg), ["Right Ctrl".to_string(), "Super Ctrl .".into(), "Super Ctrl R".into()]);
        cfg.hotkeys.insert("dictate".into(), "SUPER + D".into());
        cfg.hotkeys.insert("retry".into(), String::new());
        assert_eq!(keys_of(&cfg), ["Super D".to_string(), "Super Ctrl .".into(), "no key".into()]);
    }
}
