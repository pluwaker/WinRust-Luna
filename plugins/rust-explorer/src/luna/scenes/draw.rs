//! Procedural GDI+ renderers for scenes 01..=06 (`Loop`, `Bars`, `Halo`, `Aurora`, `Terrain`, `WaveLine`).
#![allow(unsafe_op_in_unsafe_fn)]
use std::f32::consts::TAU;
use winrust_common::luna::{
    audio_fft::{NUM_BANDS, SpectrumFrame},
    presets,
    scenes::{SceneColorMode, SceneConfig},
    tokens,
};
use windows_sys::Win32::Graphics::GdiPlus::PointF;

use super::super::widgets::surface::Canvas;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SceneColors {
    pub primary: u32,
    pub secondary: u32,
    pub bg: u32,
    pub fg: u32,
    pub intensity: f32,
    pub sensitivity: f32,
}

pub(crate) fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let k = t.clamp(0.0, 1.0);
    let mix = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        (ca + (cb - ca) * k).round().clamp(0.0, 255.0) as u32
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

pub(crate) fn resolve_colors(
    cfg: &SceneConfig,
    profile_id: &str,
    album_rgb: Option<u32>,
    sensitivity_pct: u16,
) -> SceneColors {
    let accent = presets::preset_accent(profile_id);
    let album = album_rgb.unwrap_or(accent);
    let (primary, secondary) = match cfg.color_mode {
        SceneColorMode::Accent => (accent, lerp_rgb(accent, 0x8BE6D3, 0.35)),
        SceneColorMode::Album => (album, lerp_rgb(album, tokens::FG, 0.25)),
        SceneColorMode::Dual => (accent, album),
    };
    SceneColors {
        primary,
        secondary,
        bg: 0x0A0B10,
        fg: tokens::FG,
        intensity: (cfg.intensity_pct.min(100) as f32 / 100.0).max(0.15),
        sensitivity: (sensitivity_pct.clamp(50, 200) as f32) / 100.0,
    }
}

pub(super) fn alpha_of(base: u8, intensity: f32) -> u8 {
    ((base as f32) * intensity.clamp(0.15, 1.0)).round().clamp(0.0, 255.0) as u8
}

pub(super) fn band_at(frame: &SpectrumFrame, idx: usize, sens: f32) -> f32 {
    let raw = frame.bands[idx % NUM_BANDS];
    (raw * sens).clamp(0.0, 1.0)
}

pub(super) fn draw_backdrop(c: &Canvas, col: &SceneColors) {
    c.fill_round_rect(0.0, 0.0, c.w as f32, c.h as f32, 0.0, tokens::argb(col.bg, 255));
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let max_r = (c.w.max(c.h) as f32) * 0.45;
    for (frac, a, rgb) in [
        (1.00, 18u8, col.secondary),
        (0.68, 24u8, col.primary),
        (0.36, 30u8, col.primary),
    ] {
        c.fill_circle(cx, cy, max_r * frac, tokens::argb(rgb, alpha_of(a, col.intensity)));
    }
}

pub(super) fn draw_loop(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let base_r = (c.w.min(c.h) as f32) * 0.28;
    let steps = 96usize;
    for ring in (0..4).rev() {
        let rf = ring as f32;
        let r_scale = 0.72 + rf * 0.16;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let ang = t * TAU + phase * (0.28 + rf * 0.06);
            let bi = ((t * 2.0).fract() * NUM_BANDS as f32) as usize;
            let energy = band_at(frame, bi, col.sensitivity);
            let wave = (ang * 3.0 + phase * 1.1).sin() * 0.08 + energy * 0.28;
            let rr = base_r * r_scale * (1.0 + wave);
            pts.push(PointF { X: cx + ang.cos() * rr, Y: cy + ang.sin() * rr });
        }
        let rgb = lerp_rgb(col.primary, col.secondary, rf / 3.0);
        let a = alpha_of((210.0 - rf * 42.0) as u8, col.intensity);
        let stroke = (3.4 - rf * 0.6).max(1.2);
        c.draw_polyline(&pts, stroke, tokens::argb(rgb, a));
    }
    let core_r = base_r * (0.34 + frame.rms.clamp(0.0, 1.0) * col.sensitivity * 0.18);
    c.fill_circle(cx, cy, core_r, tokens::argb(col.primary, alpha_of(40, col.intensity)));
    c.stroke_arc(cx, cy, core_r, 1.4, 0.0, 360.0, tokens::argb(col.fg, alpha_of(70, col.intensity)));
}

pub(super) fn draw_bars(c: &Canvas, frame: &SpectrumFrame, _phase: f32, col: &SceneColors) {
    let pad_x = (c.w as f32) * 0.08;
    let span_w = (c.w as f32 - pad_x * 2.0).max(32.0);
    let slot_w = span_w / NUM_BANDS as f32;
    let bar_w = (slot_w * 0.62).max(2.0);
    let base_y = (c.h as f32) * 0.68;
    let max_h = (c.h as f32) * 0.48;
    for i in 0..NUM_BANDS {
        let v = band_at(frame, i, col.sensitivity).max(0.05);
        let bh = (v * max_h).max(4.0);
        let x = pad_x + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
        let rgb = lerp_rgb(col.primary, col.secondary, i as f32 / (NUM_BANDS - 1) as f32);
        c.fill_round_rect(x, base_y - bh, bar_w, bh, bar_w * 0.45, tokens::argb(rgb, alpha_of(220, col.intensity)));
        // Soft peak cap
        c.fill_round_rect(x, base_y - bh - 5.0, bar_w, 2.5, 1.2, tokens::argb(col.fg, alpha_of(185, col.intensity)));
        // Mirrored reflection
        let rh = (bh * 0.34).max(2.0);
        c.fill_round_rect(x, base_y + 4.0, bar_w, rh, bar_w * 0.45, tokens::argb(rgb, alpha_of(68, col.intensity)));
    }
}

pub(super) fn draw_halo(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let r = (c.w.min(c.h) as f32) * 0.24;
    let boost = 1.0 + frame.rms.clamp(0.0, 1.0) * col.sensitivity * 0.25;
    for (scale, a, rgb) in [(1.85, 22u8, col.secondary), (1.42, 34u8, col.primary), (1.12, 52u8, col.primary)] {
        c.fill_circle(cx, cy, r * scale * boost, tokens::argb(rgb, alpha_of(a, col.intensity)));
    }
    let spokes = 64usize;
    for i in 0..spokes {
        let ang = (i as f32 / spokes as f32) * TAU + phase * 0.2;
        let energy = band_at(frame, i / 2, col.sensitivity);
        let len = r * (0.14 + energy * 0.65);
        let r0 = r * 1.02;
        let r1 = r0 + len;
        let rgb = lerp_rgb(col.primary, col.secondary, i as f32 / spokes as f32);
        c.draw_line(
            cx + ang.cos() * r0,
            cy + ang.sin() * r0,
            cx + ang.cos() * r1,
            cy + ang.sin() * r1,
            (c.w.min(c.h) as f32 * 0.008).clamp(1.6, 4.0),
            tokens::argb(rgb, alpha_of(220, col.intensity)),
        );
    }
    c.stroke_arc(cx, cy, r, 2.2, 0.0, 360.0, tokens::argb(col.fg, alpha_of(200, col.intensity)));
}

pub(super) fn draw_aurora(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let segs = 40usize;
    for layer in 0..4 {
        let lf = layer as f32;
        let base_y = (c.h as f32) * (0.28 + lf * 0.14);
        let amp = (c.h as f32) * (0.09 + band_at(frame, layer * 6, col.sensitivity) * 0.14);
        let mut poly = Vec::with_capacity(segs + 3);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let e = band_at(frame, (t * (NUM_BANDS - 1) as f32) as usize, col.sensitivity);
            let y = base_y + (t * TAU * (1.2 + lf * 0.35) + phase * (0.4 + lf * 0.15)).sin() * amp * (0.55 + e * 0.9);
            poly.push(PointF { X: t * c.w as f32, Y: y });
        }
        let thick = (c.h as f32) * (0.12 + lf * 0.02);
        for i in (0..=segs).rev() {
            let t = i as f32 / segs as f32;
            poly.push(PointF { X: t * c.w as f32, Y: poly[i].Y + thick });
        }
        let rgb = lerp_rgb(col.primary, col.secondary, lf / 3.0);
        c.fill_poly(&poly, tokens::argb(rgb, alpha_of((92 - layer * 14) as u8, col.intensity)));
    }
}

pub(super) fn draw_terrain(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let rows = 8usize;
    let cols = 32usize;
    for r in 0..rows {
        let rf = r as f32 / (rows - 1) as f32;
        let y_base = (c.h as f32) * (0.30 + rf * 0.56);
        let lift = (c.h as f32) * (0.09 + rf * 0.12);
        let mut pts = Vec::with_capacity(cols);
        for i in 0..cols {
            let t = i as f32 / (cols - 1) as f32;
            let bell = (1.0 - ((t - 0.5) * 2.0).powi(2)).max(0.0);
            let e = band_at(frame, (i + r * 3) % NUM_BANDS, col.sensitivity);
            let ridge = (t * 9.0 + rf * 4.0 + phase * 0.35).sin().abs() * 0.45 + e * 0.95;
            pts.push(PointF { X: t * c.w as f32, Y: y_base - ridge * bell * lift });
        }
        let rgb = lerp_rgb(col.secondary, col.primary, rf);
        c.draw_polyline(&pts, 1.4 + rf * 1.4, tokens::argb(rgb, alpha_of((110.0 + rf * 120.0) as u8, col.intensity)));
    }
}

pub(super) fn draw_wave_line(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let cy = (c.h as f32) * 0.5;
    let segs = 96usize;
    for line in 0..3 {
        let lf = line as f32;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let env = (t * std::f32::consts::PI).sin();
            let e = band_at(frame, (t * (NUM_BANDS - 1) as f32) as usize, col.sensitivity);
            let y = cy + ((t * TAU * (2.5 + lf) + phase * (1.0 + lf * 0.35)).sin())
                * (c.h as f32 * (0.10 + e * 0.24) * env * (1.0 - lf * 0.22));
            pts.push(PointF { X: t * c.w as f32, Y: y });
        }
        let rgb = lerp_rgb(col.primary, col.secondary, lf * 0.45);
        c.draw_polyline(&pts, (3.2 - lf * 0.8).max(1.2), tokens::argb(rgb, alpha_of((230 - line * 55) as u8, col.intensity)));
    }
}
