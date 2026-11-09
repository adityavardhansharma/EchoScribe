//! The capsule at the edge of the screen: a layer-shell overlay that never takes focus. It is a
//! light: ember while it hears you, cool white while it works, green when the words land, and
//! it spills that light onto whatever is behind it. A small chip above it says where the words
//! are going (app · personality) or what mode you're in (editing a selection, writing,
//! hands-free).

use rune::{Color, Cx, El, Shadow, Spring, TextStyle, col, el, row, text};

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
}

impl Default for OverlayState {
    fn default() -> Self {
        OverlayState { phase: Phase::Idle, levels: vec![0.0; 22], secs: 0.0, prefs: config::Overlay::default(), shown: false, live: String::new(), landed_at: None }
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
        .px(10.0)
        .gap(7.0)
        .items_center()
        .radius(12.0)
        .fill(c("#141417").alpha(0.72))
        .backdrop_blur(18.0)
        .border(1.0, color.alpha(0.35))
        .shadow(6.0, 16.0, black(0.5))
        .transition(rune::Transition::offset(0.0, 6.0))
        .child(el().size(5.0, 5.0).radius(2.5).fill(color))
        .child(text(label_text).font(TextStyle::new(11.0, 500.0)).color(ink2()).max_lines(1))
}

fn wave(s: &OverlayState, fire: bool, count: usize) -> El {
    let levels = &s.levels[s.levels.len().saturating_sub(count)..];
    match s.prefs.wave.as_str() {
        "Dot only" => text("Listening").font(TextStyle::new(12.5, 400.0)).color(c("#FFE9DC")),
        "Line" => {
            let mut line = row().w(count as f32 * 5.5).h(22.0).items_center();
            for l in levels {
                line = line.child(el().grow(1.0).h(1.6 + l * 9.0).radius(1.0).fill(c("#FFE9DC")).motion(SNAP));
            }
            line
        }
        _ => {
            let mut bars = row().h(24.0).items_center().gap(3.0);
            for l in levels {
                let hb = if fire { 4.0 + l * 20.0 } else { 3.0 + l * 19.0 };
                bars = bars.child(el().w(2.5).h(hb).radius(1.25).fill(c("#FFE9DC")).motion(Spring::new(0.12, 0.0)));
            }
            bars
        }
    }
}

/// The capsule and its light, without the overlay's full-surface wrapper. The settings page
/// draws this as its preview.
pub fn view_inner(s: &OverlayState) -> El {
    let p = &s.prefs;
    let (scale, h) = match p.size.as_str() {
        "Compact" => (0.85, 34.0),
        "Large" => (1.2, 48.0),
        _ => (1.0, 40.0),
    };
    let top = p.position == "Top";
    let violet = c("#C9B8FF");
    let (spill, border, glow, w): (Color, Color, Color, f32) = match &s.phase {
        Phase::Idle => (Color::TRANSPARENT, white(0.12), Color::TRANSPARENT, 10.0),
        Phase::Listening { near_cap, mode, .. } => {
            let e = if *near_cap { c("#FF5A28") } else { ember() };
            let edge = if matches!(mode, Mode::Dictate) { c("#FF8C64") } else { violet };
            let width = if !s.live.is_empty() { 470.0 } else if *near_cap { 268.0 } else { 244.0 };
            (e.alpha(if p.fire { 0.42 } else { 0.30 }), edge.alpha(if p.fire { 0.75 } else { 0.5 }), e.alpha(0.38), width)
        }
        Phase::Transcribing { .. } => (c("#DCE6FF").alpha(0.16), if p.spark { c("#BFD3FF").alpha(0.9) } else { white(0.18) }, c("#AAC4FF").alpha(if p.spark { 0.35 } else { 0.14 }), 196.0),
        Phase::Cleaning { .. } => (c("#E6E1FF").alpha(0.16), if p.spark { c("#BFD3FF").alpha(0.9) } else { white(0.18) }, c("#C8BEFF").alpha(0.16), 300.0),
        Phase::Working { .. } => (violet.alpha(0.18), if p.spark { c("#BFD3FF").alpha(0.9) } else { violet.alpha(0.5) }, violet.alpha(0.25), 380.0),
        Phase::Done { .. } => (ok().alpha(0.16), ok().alpha(0.42), ok().alpha(0.22), if p.show_result { 320.0 } else { 120.0 }),
        Phase::Notice(_) => (warm().alpha(0.12), warm().alpha(0.4), warm().alpha(0.2), 300.0),
        Phase::Error(_) => (bad().alpha(0.2), bad().alpha(0.5), bad().alpha(0.25), 320.0),
    };
    let w = w * scale;
    let mut inner = row().h_full().w_full().px(14.0).gap(10.0).items_center().justify_center();
    let mut above: Option<El> = None;
    match &s.phase {
        Phase::Idle => {}
        Phase::Listening { near_cap, mode, app, persona, locked, paused, code, phone, .. } => {
            let via = if *phone { " · phone mic" } else { "" };
            let code_tag = if *code { " · code" } else { "" };
            above = Some(match (mode, locked) {
                _ if *paused => chip("Paused · Super Ctrl . resumes".into(), warm()),
                (Mode::Dictate, true) => chip(format!("Hands-free{via}{code_tag} · press Right Ctrl to send"), warm()),
                (Mode::Command(n), _) => chip(format!("Editing selection · {n} words · say what to change"), violet),
                (Mode::Write, _) => chip("Write · say what you want written".into(), violet),
                (Mode::Note, _) => chip("Note · into your scratchpad".into(), warm()),
                (Mode::Long, _) => chip("Recording · press again to stop · summary after".into(), warm()),
                (Mode::Template(id), _) => chip(format!("Template · {id}"), violet),
                _ => chip(format!("{app} · {persona}{code_tag}{via}"), ember()),
            });
            inner = inner.child(el().size(7.0, 7.0).radius(3.5).fill(ember()).shadow(0.0, 14.0, ember()));
            if s.live.is_empty() {
                inner = inner.child(row().grow(1.0).justify_center().child(wave(s, p.fire, 20)));
            } else {
                inner = inner.child(wave(s, false, 6)).child(text(tail(&s.live, 58)).font(TextStyle::new(12.5, 400.0)).color(c("#FFE9DC")).max_lines(1).grow(1.0).min_w(0.0));
            }
            let secs = s.secs as u32;
            inner = inner.child(text(format!("{}:{:02}", secs / 60, secs % 60)).font(TextStyle::new(11.5, 500.0).mono().features("'tnum' 1")).color(if *near_cap { c("#FF8C64") } else { ink() }));
        }
        Phase::Transcribing { model } => {
            inner = inner
                .child(el().w(48.0).h(2.0).radius(1.0).fill(white(0.7)).looping(rune::LoopSpec::opacity(1.2, 0.0, 0.35, 1.0)))
                .child(text("Transcribing").font(TextStyle::new(12.5, 400.0)).color(ink()))
                .child(text(short(model)).font(mono(11.0)).color(ink3()));
        }
        Phase::Cleaning { engine, persona } => {
            above = Some(chip(persona.clone(), c("#E6E1FF")));
            inner = inner
                .child(row().gap(3.0).children((0..3).map(|i| el().size(4.0, 4.0).radius(2.0).fill(ink()).looping(rune::LoopSpec::opacity(1.0, i as f64 * 0.18, 0.25, 1.0)))))
                .child(text("Cleaning up").font(TextStyle::new(12.5, 400.0)).color(ink()))
                .child(text(short(engine)).font(mono(11.0)).color(ink3()).max_lines(1));
        }
        Phase::Working { title, detail } => {
            inner = inner
                .child(row().gap(3.0).children((0..3).map(|i| el().size(4.0, 4.0).radius(2.0).fill(violet).looping(rune::LoopSpec::opacity(1.0, i as f64 * 0.18, 0.25, 1.0)))))
                .child(text(title.clone()).font(TextStyle::new(12.5, 500.0)).color(ink()))
                .child(text(detail.clone()).font(TextStyle::new(11.5, 400.0)).color(ink3()).max_lines(1).grow(1.0).min_w(0.0));
        }
        Phase::Done { text: t, latency_ms, copied, app, unsure, .. } => {
            if !unsure.is_empty() {
                above = Some(chip(format!("Check: {}", unsure.join(", ")), warm()));
            }
            inner = inner.child(text("✓").font(TextStyle::new(14.0, 600.0)).color(ok()));
            if p.show_result {
                inner = inner.child(text(if *copied { "Copied · press Ctrl V".to_string() } else { t.clone() }).font(TextStyle::new(12.5, 400.0)).color(ink()).max_lines(1).grow(1.0).min_w(0.0));
                inner = inner.child(text(format!("{app} · {:.2} s", *latency_ms as f32 / 1000.0)).font(mono(11.0)).color(ink3()));
            }
        }
        Phase::Notice(n) => {
            inner = inner.child(text(n.clone()).font(TextStyle::new(12.5, 500.0)).color(warm()).max_lines(1));
        }
        Phase::Error(e) => {
            inner = inner.child(el().size(7.0, 7.0).radius(3.5).fill(bad()).shadow(0.0, 12.0, bad())).child(text(e.clone()).font(TextStyle::new(12.5, 400.0)).color(ink()).max_lines(1).grow(1.0).min_w(0.0));
            if !e.contains("password") && !e.contains("Select some text") {
                above = Some(chip("Audio kept · Super Ctrl R retries".into(), bad()));
            }
        }
    }
    let idle = matches!(s.phase, Phase::Idle);
    let capsule = row()
        .key("capsule")
        .w(w)
        .h(if idle { 10.0 } else { h })
        .radius(if idle { 5.0 } else { h / 2.0 })
        .fill(c("#141417").alpha(if idle { 0.85 } else { 0.66 }))
        .backdrop_blur(24.0)
        .border(1.0, border)
        .box_shadow(Shadow { x: 0.0, y: 14.0, blur: 40.0, spread: 0.0, color: black(0.6), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 40.0, spread: 0.0, color: glow, inset: false })
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: c("#FFE6D2").alpha(if idle { 0.0 } else { 0.2 }), inset: true })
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
    // Real effects (rune-fx, see `fx`) at slots the size of the capsule: fire off its top edge
    // while listening, a charged arc while working, sparks when the words land.
    let ch = if idle { 10.0 } else { h };
    let slot = |mark: u32, bleed: f32| rune::effect(mark).effect_bleed(bleed).size(w, ch).radius(ch / 2.0).absolute(0.0, 0.0).inert();
    let capsule = el()
        .size(w, ch)
        .motion(MORPH)
        .child(slot(super::fx::GLOW, 40.0))
        .child(slot(super::fx::FIRE, 90.0))
        .child(capsule.absolute(0.0, 0.0))
        .child(slot(super::fx::ARC, 16.0))
        .child(slot(super::fx::SPARK, 40.0));
    let fire = el();
    let mut stack = col().items_center().gap(8.0);
    if top {
        stack = stack.child(capsule);
        if let Some(a) = above {
            stack = stack.child(a);
        }
    } else {
        if let Some(a) = above {
            stack = stack.child(a);
        }
        stack = stack.child(capsule);
    }
    let lane = col().w_full().h_full().items_center();
    let lane = if top { lane.justify_start().pt(16.0) } else { lane.justify_end().pb(16.0) };
    el().key("ov").w_full().h_full().child(light).child(fire).child(lane.child(stack))
}

pub fn view(s: &OverlayState, cx: &mut Cx<OverlayState>) -> El {
    if s.prefs.position.is_empty() {
        cx.reduced_motion(false);
    }
    view_inner(s).w_full().h_full()
}

/// What the overlay's effects show now (fire and arcs follow the overlay's own switches).
pub fn mood(s: &OverlayState) -> super::fx::Mood {
    super::fx::Mood {
        listening: matches!(s.phase, Phase::Listening { paused: false, .. }),
        working: matches!(s.phase, Phase::Transcribing { .. } | Phase::Cleaning { .. } | Phase::Working { .. }),
        level: s.levels.last().copied().unwrap_or(0.0),
        landed: super::fx::since(s.landed_at),
        calm: false,
        fire: s.prefs.fire,
        arcs: s.prefs.spark,
    }
}
