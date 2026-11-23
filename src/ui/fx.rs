//! Real light and real materials: Rune's GPU effect layers (rune-fx) painted at `effect` slots
//! in the window and the overlay.
//!
//! A slot is an empty element tagged with one of the marks below; its `effect_data` says what it
//! shows right now (which metal, how loud the voice is, which colour). So the view decides, and
//! this file only turns (mark, data) into a rune-fx layer: liquid metal you grab, glass that
//! bends the waveform behind it, fire that rises with your voice, lightning while the words are
//! worked on, sparks and a ring when they land.
//!
//! Three clocks: `Real` runs with the window (fire, lightning), `Stir` only advances while the
//! pointer moves or something is happening (metal ripples when you touch the window and settles
//! when you stop, so an idle window draws nothing), `Landed` counts from the last landing.

use std::time::Instant;

use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune_fx::{
    AuroraParams, ElectricParams, ElectricStyle, FireParams, FireStyle, FxFrame, FxLayer, FxOptions, FxRenderer, FxSlot, GlowParams, GlowStyle, GrainParams, LensParams, LiquidMetalParams, PlasticParams, PulseParams, PulseStyle,
    Rgb, Shape, ShimmerParams, SparkleParams, rgb,
};

/// Light on the real clock. Data: `[style 0 soft · 1 neon · 2 aura, hue, power 0..1, radius]`.
pub const GLOW: u32 = 0xEC01;
/// Flames off the top edge. Data: `[level 0..1, hue (0 ember · 4 plasma), max height, embers]`.
pub const FIRE: u32 = 0xEC02;
/// Electricity. Data: `[style 0 charged · 1 border, hue, level 0..1, 0]`.
pub const BOLT: u32 = 0xEC03;
/// A burst of sparks when the text lands. Data: `[hue, count, size, 0]`.
pub const SPARK: u32 = 0xEC04;
/// A ring that runs out from the centre when the text lands. Data: `[hue, 0, 0, 0]`.
pub const RING: u32 = 0xEC05;
/// Liquid metal. Data: `[variant 0 chrome · 1 gold · 2 gunmetal · 3 rose, border pt (0 fills), live 0/1, 0]`.
pub const METAL: u32 = 0xEC06;
/// Glass that bends what is behind it. Data: `[frost 0..1, bevel, depth, tint amount]`.
pub const LENS: u32 = 0xEC07;
/// Curtains of colour inside a shape. Data: `[hue, intensity, live 0/1, 0]`.
pub const AURORA: u32 = 0xEC08;
/// Film grain. Data: `[amount, 0, 0, 0]`.
pub const GRAIN: u32 = 0xEC09;
/// A sheen that sweeps across. Data: `[intensity, period, hue, 0]`.
pub const SHIMMER: u32 = 0xEC0A;
/// A pulse. Data: `[style 0 breathe · 1 heartbeat · 2 radar, hue, intensity, reach]`.
pub const BEAT: u32 = 0xEC0B;
/// A resting aura on the stir clock. Data: `[hue, power, radius, 0]`.
pub const HALO: u32 = 0xEC0C;

/// Moulded plastic, for keys. Data: `[colour 0 graphite · 1 ember · 2 bone, roughness, dome, 0]`.
pub const PLASTIC: u32 = 0xEC0D;

/// A bolt between the slot's left and right ends. Data: `[hue, level, 0, 0]`.
pub const WIRE: u32 = 0xEC0E;

/// A ripple through the thing you just touched, plus sparks if it switched on. Data: `[hue, sparks 0/1, 0, 0]`.
pub const TOUCH: u32 = 0xEC0F;

static TOUCHED: std::sync::Mutex<Option<(String, Instant)>> = std::sync::Mutex::new(None);

/// Call when a control is pressed: for the next second its `TOUCH` slot ripples.
pub fn touch(key: &str) {
    *TOUCHED.lock().unwrap() = Some((key.to_string(), Instant::now()));
}

/// Whether `key` was touched within the last second or so (so its view should hold a slot).
pub fn touched(key: &str) -> bool {
    TOUCHED.lock().unwrap().as_ref().is_some_and(|(k, t)| k == key && t.elapsed().as_secs_f32() < 1.4)
}

fn touch_age() -> Option<f32> {
    TOUCHED.lock().unwrap().as_ref().map(|(_, t)| t.elapsed().as_secs_f32())
}

pub const EMBER: f32 = 0.0;
pub const VOLT: f32 = 1.0;
pub const MINT: f32 = 2.0;
pub const RED: f32 = 3.0;
pub const VIOLET: f32 = 4.0;
pub const CREAM: f32 = 5.0;

/// (colour, white-hot core, a third for auras).
fn hue(id: f32) -> (Rgb, Rgb, Rgb) {
    match id as u32 {
        1 => (rgb(0x4f8dff), rgb(0xeaf3ff), rgb(0x8a6bff)),
        2 => (rgb(0x3dd68c), rgb(0xe6fff2), rgb(0x2bc4c9)),
        3 => (rgb(0xff5a5a), rgb(0xffe4e1), rgb(0xff8a3d)),
        4 => (rgb(0x9b7bff), rgb(0xf1eaff), rgb(0x4fa3ff)),
        5 => (rgb(0xffd2a6), rgb(0xfff6ea), rgb(0xff8f5a)),
        _ => (rgb(0xff6a3d), rgb(0xffe2c8), rgb(0xffb45c)),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Clock {
    Real,
    Stir,
    Landed,
    Touch,
}

/// What the effects need from the state besides each slot's own data.
pub struct Mood {
    /// Seconds since the words landed.
    pub landed: Option<f32>,
    /// Reduce motion: every effect holds one calm pose.
    pub calm: bool,
    /// The pointer moved a moment ago, or a dictation is in flight: resting metal may ripple.
    pub stir: bool,
}

/// The layer a slot shows now, if any. `r` is the slot's rect in points.
fn effect(mark: u32, d: [f32; 4], r: [f32; 4], m: &Mood) -> Option<(rune_fx::Fx, Clock)> {
    use rune_fx::Fx;
    let unit = |v: f32| v.clamp(0.0, 1.0);
    Some(match mark {
        GLOW => {
            let (color, core, third) = hue(d[1]);
            let p = unit(d[2]);
            let radius = if d[3] > 0.0 { d[3] } else { 16.0 };
            let g = match d[0] as u32 {
                1 => GlowParams { style: GlowStyle::Neon, color, core, radius: radius * (0.7 + p * 0.8), intensity: 0.3 + p * 0.5, ..Default::default() },
                2 => GlowParams { style: GlowStyle::Aura, color, core, third, radius, intensity: 0.25 + p * 0.5, aura_speed: 0.2, breathe: 0.5, breathe_period: 3.6, ..Default::default() },
                _ => GlowParams { style: GlowStyle::Soft, color, core, radius, intensity: 0.2 + p * 0.7, ..Default::default() },
            };
            (Fx::glow(g), Clock::Real)
        }
        HALO => {
            let (color, core, third) = hue(d[0]);
            (Fx::glow(GlowParams { style: GlowStyle::Aura, color, core, third, radius: d[2].max(8.0), intensity: unit(d[1]), aura_speed: 0.16, breathe: 0.5, breathe_period: 4.2, ..Default::default() }), Clock::Stir)
        }
        FIRE => {
            let l = unit(d[0]);
            let max = if d[2] > 0.0 { d[2] } else { 70.0 };
            let mut f = if d[1] as u32 == 4 { FireParams { style: FireStyle::Top, embers: 10, ..FireParams::plasma() } } else { FireParams::default() };
            f.height = max * (0.28 + l * 0.72);
            f.scale = (max * 0.28).clamp(7.0, 22.0);
            f.intensity = (0.35 + l * 0.8).min(1.15);
            f.embers = if m.calm { 0 } else { d[3] as u32 };
            f.ember_rise = max * 0.9;
            f.speed = 1.3 + l * 0.9;
            (Fx::fire(f), Clock::Real)
        }
        BOLT => {
            let (color, core, cool) = hue(d[1]);
            let l = unit(d[2]);
            let e = if d[0] as u32 == 1 {
                ElectricParams { style: ElectricStyle::Border, color, core, cool, amplitude: 1.6 + l * 5.0, glow: 4.0 + l * 4.0, forks: 0.25 + l * 0.5, fork_len: 10.0 + l * 16.0, speed: 2.4 + l * 2.0, intensity: 0.75 + l * 0.35, ..Default::default() }
            } else {
                ElectricParams { color, core, cool, intensity: 0.7 + l * 0.3, ..ElectricParams::charged() }
            };
            (Fx::electric(e), Clock::Real)
        }
        TOUCH => {
            let age = touch_age().filter(|t| *t < 1.3)?;
            let (color, core, _) = hue(d[0]);
            if d[1] > 0.5 {
                if m.calm {
                    return None;
                }
                (Fx::sparkles(SparkleParams { color, count: 9, size: 5.0, margin: 10.0, life: 0.7, burst: Some(0.0), ..Default::default() }), Clock::Touch)
            } else {
                let _ = age;
                (Fx::pulse(PulseParams { style: PulseStyle::Ripple { at: [r[0] + 22.0, r[1] + r[3] / 2.0] }, color, core, t0: 0.0, duration: 0.7, width: 1.8, intensity: 0.7, reach: 0.0, ..Default::default() }), Clock::Touch)
            }
        }
        WIRE => {
            let (color, core, cool) = hue(d[0]);
            let y = r[1] + r[3] / 2.0;
            let l = unit(d[1]);
            (Fx::electric(ElectricParams { style: ElectricStyle::Arc { a: [r[0], y], b: [r[0] + r[2], y] }, color, core, cool, amplitude: 3.0 + l * 5.0, glow: 5.0, forks: 0.5, fork_len: 14.0, speed: 3.6, strands: 2, ..Default::default() }), Clock::Real)
        }
        SPARK => {
            m.landed.filter(|t| *t < 2.2 && !m.calm)?;
            let (color, ..) = hue(d[0]);
            (Fx::sparkles(SparkleParams { color, count: (d[1] as u32).clamp(4, 40), size: if d[2] > 0.0 { d[2] } else { 6.0 }, margin: 18.0, burst: Some(0.0), ..Default::default() }), Clock::Landed)
        }
        RING => {
            m.landed.filter(|t| *t < 1.1)?;
            let (color, core, _) = hue(d[0]);
            (Fx::pulse(PulseParams { style: PulseStyle::Ripple { at: [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0] }, color, core, t0: 0.0, duration: 0.9, width: 2.2, intensity: 0.9, reach: 0.0, ..Default::default() }), Clock::Landed)
        }
        METAL => {
            let mut p = match d[0] as u32 {
                1 => LiquidMetalParams::gold(),
                2 => LiquidMetalParams::gunmetal(),
                3 => LiquidMetalParams::rose(),
                _ => LiquidMetalParams::chrome(),
            };
            let small = r[2].min(r[3]);
            p.bevel = (small * 0.42).min(14.0);
            p.scale = (small * 1.6).clamp(40.0, 120.0);
            let live = d[2] > 0.5;
            // A hairline of metal is a still, polished edge: ripples would read as dashes.
            if d[1] > 0.0 && d[1] < 1.8 && !live {
                p.flow = 0.0;
                p.dome = 0.2;
            }
            if live {
                p.speed = 0.6;
                p.flow = 0.75;
            }
            let f = if d[1] > 0.0 { Fx::fill(p.border(d[1])) } else { Fx::fill(p) };
            (f, if live { Clock::Real } else { Clock::Stir })
        }
        LENS => (
            Fx::lens(LensParams { frost: unit(d[0]), bevel: if d[1] > 0.0 { d[1] } else { 14.0 }, depth: if d[2] > 0.0 { d[2] } else { 16.0 }, tint: rgb(0xfff1e2), tint_amount: unit(d[3]), shadow: 0.45, ..Default::default() }),
            Clock::Stir,
        ),
        AURORA => {
            let (a, _, b) = hue(d[0]);
            let c = hue(if d[0] as u32 == 1 { 4.0 } else { 5.0 }).0;
            (Fx::aurora(AuroraParams { a, b, c, scale: (r[2] * 0.22).clamp(90.0, 260.0), speed: 0.22, intensity: unit(d[1]), feather: 60.0 }), if d[2] > 0.5 { Clock::Real } else { Clock::Stir })
        }
        PLASTIC => {
            let color = match d[0] as u32 {
                1 => rgb(0xff6a3d),
                2 => rgb(0xe6e2da),
                _ => rgb(0x17171b),
            };
            (Fx::fill(PlasticParams { color, roughness: d[1].clamp(0.0, 1.0), dome: d[2].clamp(-1.0, 1.0), bevel: (r[3] * 0.2).clamp(3.0, 7.0), ..PlasticParams::glossy() }), Clock::Stir)
        }
        GRAIN => (Fx::grain(GrainParams { amount: d[0].clamp(0.0, 0.2), fps: 0.0, feather: 0.0 }), Clock::Stir),
        SHIMMER => (Fx::shimmer(ShimmerParams { color: hue(d[2]).1, intensity: unit(d[0]), period: if d[1] > 0.0 { d[1] } else { 1.6 }, band: (r[2] * 0.18).clamp(18.0, 60.0), pause: 0.15, feather: 1.0, ..Default::default() }), Clock::Real),
        BEAT => {
            let (color, core, _) = hue(d[1]);
            let style = match d[0] as u32 {
                1 => PulseStyle::Heartbeat,
                2 => PulseStyle::Radar,
                _ => PulseStyle::Breathe,
            };
            (Fx::pulse(PulseParams { style, color, core, intensity: unit(d[2]), reach: if d[3] > 0.0 { d[3] } else { 30.0 }, period: if d[0] as u32 == 2 { 2.2 } else { 1.5 }, ..Default::default() }), Clock::Real)
        }
        _ => return None,
    })
}

/// Seconds since `t`, for the landing burst.
pub fn since(t: Option<Instant>) -> Option<f32> {
    t.map(|t| t.elapsed().as_secs_f32())
}

/// The compositor: Rune's frame, with rune-fx layers painted at the slots that want one.
pub struct Fx<S: 'static> {
    fx: Option<FxRenderer>,
    key: Option<DeviceKey>,
    mood: fn(&S) -> Mood,
    moving: bool,
    /// The stir clock and how fast it runs now (0 at rest, 1 while stirred).
    stir_t: f32,
    stir_k: f32,
    last: Option<f32>,
}

impl<S: 'static> Fx<S> {
    pub fn new(mood: fn(&S) -> Mood) -> Fx<S> {
        Fx { fx: None, key: None, mood, moving: false, stir_t: 7.3, stir_k: 0.0, last: None }
    }
}

impl<S: 'static> Compositor<S> for Fx<S> {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        // Rune turns effect marks on for a window with a compositor but not for an overlay, and
        // without them every slot here reads as mark 0 and paints nothing. Ask for them; the
        // frame after this one has them.
        if !f.rt.track_marks {
            f.rt.track_marks = true;
        }
        let key = f.device_key();
        if self.key != Some(key) {
            self.fx = None;
            self.key = Some(key);
        }
        let mood = (self.mood)(&f.rt.state);
        let t = f.rt.clock as f32;
        let dt = self.last.map_or(0.0, |l| (t - l).clamp(0.0, 0.1));
        self.last = Some(t);
        let want = if mood.stir && !mood.calm { 1.0 } else { 0.0 };
        self.stir_k += (want - self.stir_k) * (1.0 - (-dt * 4.0).exp());
        if (want - self.stir_k).abs() < 0.01 {
            self.stir_k = want;
        }
        self.stir_t += dt * self.stir_k;
        let stirring = self.stir_k > 0.0 || want > 0.0;

        let mut slots: Vec<(u32, rune::render::Instance)> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        let mut moving = false;
        for (n, i) in f.rt.instances.iter().enumerate() {
            if i.params[1] != KIND_EFFECT {
                continue;
            }
            let mark = f.rt.marks.get(n).copied().unwrap_or(0);
            let k = i.params[3].max(0.01);
            let [x, y, w, h] = i.rect.map(|v| v / k);
            if w < 1.0 || h < 1.0 {
                continue;
            }
            let Some((e, clock)) = effect(mark, i.uv, [x, y, w, h], &mood) else { continue };
            let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
            let time = match clock {
                Clock::Real => t,
                Clock::Stir => self.stir_t,
                Clock::Landed => mood.landed.unwrap_or(0.0),
                Clock::Touch => touch_age().unwrap_or(9.0),
            };
            let mut layer = e.on(Shape::rounded(x, y, w, h, r)).at(time).seed(mark.wrapping_add(n as u32 * 7));
            layer.reduced_motion = mood.calm;
            moving |= layer.is_animating() && (clock != Clock::Stir || stirring);
            layers.push(layer);
            slots.push((n as u32, *i));
        }
        self.moving = moving || (stirring && self.stir_k != want);
        if layers.is_empty() {
            f.draw_ui();
            return;
        }
        let (device, queue, size) = (f.device, f.queue, f.size);
        let fx = self.fx.get_or_insert_with(|| FxRenderer::new(device, f.format, FxOptions::default()));
        fx.set_srgb_blend(f.srgb_blend());
        fx.add_format(device, wgpu::TextureFormat::Rgba16Float);
        let placements: Vec<FxSlot> = slots.iter().map(|(_, i)| FxSlot::default().scale(i.params[3]).clip(i.clip, i.fade)).collect();
        fx.prepare_with_slots(device, queue, &FxFrame { viewport: [size.0, size.1], scale: 1.0, layers: &layers, backdrop: None, sources: &[] }, &placements);
        let clear = f.rt.clear_color();
        f.ui.prepare(device, queue, &mut f.rt.text.atlas, &f.rt.instances, size);
        // Glass reads what is behind it: its slot hands over a copy of the frame so far.
        let mut bound = vec![false; layers.len()];
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            let Some(k) = slots.iter().position(|(at, _)| *at == s.index) else { return };
            match phase {
                EffectPhase::Backdrop(enc) => {
                    if let Some(b) = s.backdrop {
                        fx.blur_backdrop(device, queue, enc, b, k);
                        bound[k] = true;
                    }
                }
                EffectPhase::Draw(pass) => {
                    if !layers[k].fx.needs_backdrop() || bound[k] {
                        fx.draw_layer_in(pass, s.format, s.origin, k);
                    }
                }
            }
        });
    }

    fn animating(&self) -> bool {
        self.moving
    }
}
