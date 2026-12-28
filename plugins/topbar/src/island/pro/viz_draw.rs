//! GDI+ rendering helpers for Island Pro music visualizer droplets and live 4-bar mini-equalizer.

use super::super::*;
use super::viz::{snapshot_spectrum, with_droplets};
use super::wave::{self, FG_WHITE};
use windows_sys::Win32::Graphics::GdiPlus::GdipFillEllipse;

unsafe fn draw_ellipse(dc: HDC, cx: f32, cy: f32, rx: f32, ry: f32, argb: u32) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb, &mut br);
    if !br.is_null() {
        GdipFillEllipse(g, br as *mut GpBrush, cx - rx, cy - ry, rx * 2.0, ry * 2.0);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

fn droplet_geom(t: f32, y_off: f32, vy: f32, radius: f32, life: f32, wx0: f32, span: f32, bot_base: f32, scale: f32, pad: f32) -> (f32, f32, f32, f32, f32) {
    let fade = life.clamp(0.0, 1.0);
    let rx = (radius * (0.45 + 0.55 * fade) * scale).max(1.0) + pad;
    let stretch = (vy / 38.0).clamp(0.0, 1.2);
    let ry = rx * (1.0 + 0.28 * stretch);
    (wx0 + span * t, bot_base + y_off * scale, rx, ry, fade)
}

/// Paints soft anti-aliased fading teardrop masks in white onto the island mask surface.
pub(super) unsafe fn fill_droplet_masks(dc: HDC, wx0: f32, wx1: f32, bot_base: f32) {
    let span = (wx1 - wx0).max(0.0);
    if span <= 1.0 { return; }
    let scale = SCALE.get();
    with_droplets(|drops| {
        for d in drops {
            let (cx, cy, rx, ry, fade) = droplet_geom(d.t, d.y_off, d.vy, d.radius, d.life, wx0, span, bot_base, scale, 0.0);
            let a = (fade * 255.0).round() as u32;
            draw_ellipse(dc, cx, cy, rx, ry, (a << 24) | 0x00FF_FFFF);
        }
    });
}

/// Draws glowing colored droplets with a bright specular core (overfilled so mask AA has no dark fringe).
pub(super) unsafe fn draw_droplets(dc: HDC, wx0: f32, wx1: f32, bot_base: f32, color: u32, alpha: u8) {
    let span = (wx1 - wx0).max(0.0);
    if span <= 1.0 { return; }
    let scale = SCALE.get();
    with_droplets(|drops| {
        for d in drops {
            let (cx, cy, rx, ry, fade) = droplet_geom(d.t, d.y_off, d.vy, d.radius, d.life, wx0, span, bot_base, scale, 1.2);
            let outer_a = ((alpha as f32) * (0.55 + 0.45 * fade)).round() as u8;
            draw_ellipse(dc, cx, cy, rx, ry, wave::argb(color, outer_a));
            let core_c = mix(color, FG_WHITE, 0.38 * fade);
            draw_ellipse(dc, cx, cy - ry * 0.14, rx * 0.48, ry * 0.48, wave::argb(core_c, alpha));
        }
    });
}

/// 4-bar mini-equalizer driven by live spectrum bands when audio is active, else smooth phase fallback.
pub(super) unsafe fn draw_equalizer(dc: HDC, x: i32, mid: i32, phase: f32, color: u32) {
    let (bands, _energy, live) = snapshot_spectrum();
    if !live {
        super::super::equalizer(dc, x, mid, phase, color);
        return;
    }
    let ranges = [1..4usize, 5..9, 10..16, 17..24];
    let (bw, gap, maxh) = (sc(3).max(2), sc(2).max(1), sc(14) as f32);
    for (i, rng) in ranges.into_iter().enumerate() {
        let len = rng.len() as f32;
        let lvl = (bands[rng].iter().sum::<f32>() / len).clamp(0.0, 1.0);
        let bh = (maxh * (0.20 + 0.80 * lvl)).round() as i32;
        let bx = x + i as i32 * (bw + gap);
        round_fill(dc, RECT { left: bx, top: mid - bh / 2, right: bx + bw, bottom: mid - bh / 2 + bh }, color, bw as f32);
    }
}
