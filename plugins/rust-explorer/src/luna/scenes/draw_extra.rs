//! Procedural GDI+ renderers for scenes 07..=11 (`Vinyl`, `Constellation`, `Contours`, `Matrix`, `LyricLine`).
use std::f32::consts::TAU;
use winrust_common::luna::{
    audio_fft::{NUM_BANDS, SpectrumFrame},
    scenes::SceneId,
    tokens,
};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::{DT_CENTER, DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER}, GdiPlus::PointF}};

use super::{
    SceneRuntimeConfig,
    draw::{self, SceneColors, alpha_of, band_at, lerp_rgb},
    super::widgets::surface::Canvas,
};

fn draw_vinyl(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let r = (c.w.min(c.h) as f32) * 0.36;
    let pulse = frame.rms.clamp(0.0, 1.0) * col.sensitivity;
    c.stroke_arc(cx, cy, r * (1.08 + pulse * 0.14), 3.0, phase * 40.0, 290.0, tokens::argb(col.primary, alpha_of(180, col.intensity)));
    c.fill_circle(cx, cy, r, tokens::argb(0x14151C, 255));
    for g in 1..=6 {
        let gf = 0.42 + g as f32 * 0.09;
        let e = band_at(frame, g * 4, col.sensitivity);
        let a = alpha_of((28.0 + e * 65.0) as u8, col.intensity);
        c.stroke_arc(cx, cy, r * gf, 1.0, phase * 25.0 + g as f32 * 20.0, 320.0, tokens::argb(col.fg, a));
    }
    let lbl_r = r * 0.32;
    c.fill_circle(cx, cy, lbl_r, tokens::argb(col.primary, alpha_of(220, col.intensity)));
    c.fill_circle(cx, cy, lbl_r * 0.65, tokens::argb(col.secondary, alpha_of(150, col.intensity)));
    c.fill_circle(cx, cy, r * 0.055, tokens::argb(col.bg, 255));
}

fn draw_constellation(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let count = 24usize;
    let mut nodes = Vec::with_capacity(count);
    for i in 0..count {
        let fi = i as f32;
        let sx = (fi * 12.9898).sin() * 43_758.547;
        let sy = (fi * 78.233).sin() * 19_642.349;
        let bx = sx.fract().abs() * 0.82 + 0.09;
        let by = sy.fract().abs() * 0.78 + 0.11;
        let drift_x = (phase * 0.35 + fi * 1.3).sin() * 0.025;
        let drift_y = (phase * 0.27 + fi * 0.9).cos() * 0.025;
        let e = band_at(frame, i % NUM_BANDS, col.sensitivity);
        nodes.push((
            (bx + drift_x) * c.w as f32,
            (by + drift_y) * c.h as f32,
            e,
        ));
    }
    let max_d = (c.w.min(c.h) as f32) * 0.34;
    for i in 0..count {
        for j in (i + 1)..count {
            let dx = nodes[i].0 - nodes[j].0;
            let dy = nodes[i].1 - nodes[j].1;
            let d = (dx * dx + dy * dy).sqrt();
            if d < max_d {
                let fade = 1.0 - d / max_d;
                let e = (nodes[i].2 + nodes[j].2) * 0.5;
                let a = alpha_of(((fade * 95.0) + e * 90.0).min(200.0) as u8, col.intensity);
                let rgb = lerp_rgb(col.primary, col.secondary, fade);
                c.draw_line(nodes[i].0, nodes[i].1, nodes[j].0, nodes[j].1, 1.0 + e * 1.2, tokens::argb(rgb, a));
            }
        }
    }
    for (i, &(x, y, e)) in nodes.iter().enumerate() {
        let rr = 2.4 + e * 5.0;
        let rgb = if i % 3 == 0 { col.secondary } else { col.primary };
        c.fill_circle(x, y, rr * 1.8, tokens::argb(rgb, alpha_of(48, col.intensity)));
        c.fill_circle(x, y, rr, tokens::argb(col.fg, alpha_of(220, col.intensity)));
    }
}

fn draw_contours(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors) {
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let max_r = (c.w.min(c.h) as f32) * 0.44;
    let rings = 8usize;
    let steps = 72usize;
    for r in 0..rings {
        let rf = (r + 1) as f32 / rings as f32;
        let e = band_at(frame, r * 3, col.sensitivity);
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let ang = (i as f32 / steps as f32) * TAU;
            let wobble = (ang * 3.0 + rf * 3.5 + phase * 0.4).sin() * 0.08
                + (ang * 5.0 - phase * 0.25).cos() * 0.04;
            let rr = max_r * rf * (1.0 + wobble + e * 0.14);
            pts.push(PointF { X: cx + ang.cos() * rr * 1.25, Y: cy + ang.sin() * rr * 0.85 });
        }
        let rgb = lerp_rgb(col.primary, col.secondary, rf);
        c.draw_polyline(&pts, 1.3 + (1.0 - rf) * 1.1, tokens::argb(rgb, alpha_of((200.0 - rf * 110.0) as u8, col.intensity)));
    }
}

fn draw_matrix(c: &Canvas, frame: &SpectrumFrame, _phase: f32, col: &SceneColors) {
    let cols = 16usize;
    let rows = 10usize;
    let pad_x = (c.w as f32) * 0.10;
    let pad_y = (c.h as f32) * 0.16;
    let cell_w = ((c.w as f32 - pad_x * 2.0) / cols as f32).max(6.0);
    let cell_h = ((c.h as f32 - pad_y * 2.0) / rows as f32).max(6.0);
    let dot_r = (cell_w.min(cell_h) * 0.34).max(2.0);
    for col_i in 0..cols {
        let e = band_at(frame, col_i * 2, col.sensitivity).max(0.12);
        let lit = (e * rows as f32).round().clamp(1.0, rows as f32) as usize;
        for row_i in 0..rows {
            let from_bottom = rows - 1 - row_i;
            let x = pad_x + (col_i as f32 + 0.5) * cell_w;
            let y = pad_y + (row_i as f32 + 0.5) * cell_h;
            if from_bottom < lit {
                let t = from_bottom as f32 / (rows - 1) as f32;
                let rgb = lerp_rgb(col.primary, col.secondary, t);
                c.fill_circle(x, y, dot_r, tokens::argb(rgb, alpha_of(230, col.intensity)));
            } else {
                c.fill_circle(x, y, dot_r * 0.65, tokens::argb(col.fg, alpha_of(24, col.intensity)));
            }
        }
    }
}

fn draw_lyric_line(c: &Canvas, frame: &SpectrumFrame, phase: f32, col: &SceneColors, lyric: Option<&str>) {
    let cy = (c.h as f32) * 0.52;
    let pad_x = (c.w as f32) * 0.08;
    let segs = 64usize;
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let x = pad_x + t * (c.w as f32 - pad_x * 2.0);
        let env = (t * std::f32::consts::PI).sin().powi(2);
        let e = band_at(frame, (t * (NUM_BANDS - 1) as f32) as usize, col.sensitivity);
        let y = cy + (t * TAU * 3.0 + phase * 1.4).sin() * (e * c.h as f32 * 0.14 + 4.0) * env;
        pts.push(PointF { X: x, Y: y });
    }
    c.draw_polyline(&pts, 2.4, tokens::argb(col.primary, alpha_of(225, col.intensity)));
    let text = lyric.filter(|s| !s.trim().is_empty()).unwrap_or("♪");
    let tr = RECT {
        left: (pad_x as i32),
        top: (cy as i32) - c.px(56),
        right: c.w - (pad_x as i32),
        bottom: (cy as i32) - c.px(10),
    };
    c.draw_text(text, tr, c.px(18), 600, col.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

pub(crate) fn render_scene_frame(
    c: &Canvas,
    scene_id: SceneId,
    _cfg: &SceneRuntimeConfig,
    frame: &SpectrumFrame,
    phase: f32,
    colors: &SceneColors,
    lyric: Option<&str>,
) {
    draw::draw_backdrop(c, colors);
    match scene_id {
        SceneId::Loop => draw::draw_loop(c, frame, phase, colors),
        SceneId::Bars => draw::draw_bars(c, frame, phase, colors),
        SceneId::Halo => draw::draw_halo(c, frame, phase, colors),
        SceneId::Aurora => draw::draw_aurora(c, frame, phase, colors),
        SceneId::Terrain => draw::draw_terrain(c, frame, phase, colors),
        SceneId::WaveLine => draw::draw_wave_line(c, frame, phase, colors),
        SceneId::Vinyl => draw_vinyl(c, frame, phase, colors),
        SceneId::Constellation => draw_constellation(c, frame, phase, colors),
        SceneId::Contours => draw_contours(c, frame, phase, colors),
        SceneId::Matrix => draw_matrix(c, frame, phase, colors),
        SceneId::LyricLine => draw_lyric_line(c, frame, phase, colors, lyric),
    }
}
