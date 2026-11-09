//! Real light: Rune's GPU effect layers (rune-fx) painted at `effect` slots in the window and the
//! overlay. A slot is an empty element tagged with a mark; each frame the compositor asks the
//! app state which effect (if any) that mark should show now — so fire rises with your voice,
//! a charged arc runs while the words are worked on, sparks burst when they land, and nothing
//! is drawn (or animated) at rest.

use std::time::Instant;

use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune_fx::{
    ElectricParams, ElectricStyle, FireParams, FireStyle, FxFrame, FxLayer, FxOptions, FxRenderer, FxSlot, GlowParams, GlowStyle, Shape, SparkleParams, rgb,
};

/// The mark's aura: breathing at rest, neon ember while listening.
pub const GLOW: u32 = 0xEC01;
/// Flames off the waveform while you speak.
pub const FIRE: u32 = 0xEC02;
/// A charged arc while the words are transcribed and cleaned.
pub const ARC: u32 = 0xEC03;
/// A burst of sparks when the text lands.
pub const SPARK: u32 = 0xEC04;

/// What the brand effects need to know, from either state type.
pub struct Mood {
    pub listening: bool,
    pub working: bool,
    pub level: f32,
    /// Seconds since the words landed (sparks for ~1.5 s).
    pub landed: Option<f32>,
    pub calm: bool,
    pub fire: bool,
    pub arcs: bool,
}

/// The effect a mark shows in this mood, if any.
pub fn effect(mark: u32, m: &Mood) -> Option<rune_fx::Fx> {
    let ember = rgb(0xff6a3d);
    match mark {
        GLOW if m.listening => Some(rune_fx::Fx::glow(GlowParams {
            style: GlowStyle::Neon,
            color: ember,
            core: rgb(0xffe2c8),
            radius: 14.0 + m.level * 14.0,
            intensity: 0.28 + m.level * 0.32,
            ..Default::default()
        })),
        GLOW if !m.calm => Some(rune_fx::Fx::glow(GlowParams {
            style: GlowStyle::Aura,
            color: rgb(0xffb27a),
            core: rgb(0xfff1e2),
            third: rgb(0xff6a3d),
            radius: 18.0,
            intensity: if m.working { 0.5 } else { 0.22 },
            breathe: 0.6,
            breathe_period: 4.2,
            ..Default::default()
        })),
        FIRE if m.listening && m.fire => Some(rune_fx::Fx::fire(FireParams {
            style: FireStyle::Top,
            height: 22.0 + m.level * 64.0,
            intensity: (0.3 + m.level * 0.8).min(1.1),
            embers: if m.calm { 0 } else { 12 },
            ..Default::default()
        })),
        ARC if m.working && m.arcs => Some(rune_fx::Fx::electric(ElectricParams { style: ElectricStyle::Charged, color: rgb(0xbfd3ff), core: rgb(0xffffff), cool: rgb(0x8fa8ff), ..Default::default() })),
        SPARK => m.landed.filter(|t| *t < 1.6 && !m.calm).map(|_| rune_fx::Fx::Sparkles(SparkleParams { color: rgb(0xffe6a8), count: 14, size: 6.0, margin: 16.0, burst: Some(0.0), ..Default::default() })),
        _ => None,
    }
}

/// Seconds since `t`, for the spark burst.
pub fn since(t: Option<Instant>) -> Option<f32> {
    t.map(|t| t.elapsed().as_secs_f32())
}

/// The compositor: Rune's frame, with rune-fx layers painted at the slots that want one.
pub struct Fx<S: 'static> {
    fx: Option<FxRenderer>,
    key: Option<DeviceKey>,
    mood: fn(&S) -> Mood,
    moving: bool,
}

impl<S: 'static> Fx<S> {
    pub fn new(mood: fn(&S) -> Mood) -> Fx<S> {
        Fx { fx: None, key: None, mood, moving: false }
    }
}

impl<S: 'static> Compositor<S> for Fx<S> {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        let key = f.device_key();
        if self.key != Some(key) {
            self.fx = None;
            self.key = Some(key);
        }
        let mood = (self.mood)(&f.rt.state);
        let t = f.rt.clock as f32;
        let mut slots: Vec<(u32, rune::render::Instance)> = Vec::new();
        let mut layers: Vec<FxLayer> = Vec::new();
        for (n, i) in f.rt.instances.iter().enumerate() {
            if i.params[1] != KIND_EFFECT {
                continue;
            }
            let mark = f.rt.marks.get(n).copied().unwrap_or(0);
            let Some(e) = effect(mark, &mood) else { continue };
            let k = i.params[3].max(0.01);
            let [x, y, w, h] = i.rect.map(|v| v / k);
            let r = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
            // Sparks start where they landed: the layer clock runs from the landing.
            let time = if mark == SPARK { mood.landed.unwrap_or(0.0) } else { t };
            let mut layer = e.on(Shape::rounded(x, y, w, h, r)).at(time).seed(mark);
            layer.reduced_motion = mood.calm;
            layers.push(layer);
            slots.push((n as u32, *i));
        }
        self.moving = !layers.is_empty();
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
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            if let EffectPhase::Draw(pass) = phase {
                if let Some(k) = slots.iter().position(|(at, _)| *at == s.index) {
                    fx.draw_layer_in(pass, s.format, s.origin, k);
                }
            }
        });
    }

    fn animating(&self) -> bool {
        self.moving
    }
}
