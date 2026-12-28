//! IslandApp OLED card primitives: `#0B0C0E` surface, ambient cover glow, and gradient bars.
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use winrust_common::luna::tokens;
use windows_sys::Win32::Graphics::GdiPlus::*;
use super::{
    super::data::photo_cache::CachedPhoto,
    surface::{Canvas, Palette, add_round_rect, is_high_contrast},
};

pub(crate) const OLED_BG_RGB: u32 = 0x0B0C0E;
pub(crate) const OLED_TILE_RGB: u32 = 0x15171D;
pub(crate) const OLED_TEXT_RGB: u32 = 0xFFFFFF;
pub(crate) const OLED_MUTED_RGB: u32 = 0x7A7D88;
pub(crate) const OLED_AMBER_RGB: u32 = 0xFF9F0A;
pub(crate) const OLED_CYAN_RGB: u32 = 0x32D7EE;
pub(crate) const OLED_BLUE_RGB: u32 = 0x5AC8FA;
pub(crate) const OLED_ROSE_START_RGB: u32 = 0xFF375F;
pub(crate) const OLED_ROSE_END_RGB: u32 = 0xFF7096;

/// Samples a warm/vivid dominant glow color from cover art PBGRA, falling back to `fallback_rgb`.
pub(crate) fn sample_cover_glow(cover: Option<&CachedPhoto>, fallback_rgb: u32) -> u32 {
    let Some(pic) = cover else { return fallback_rgb; };
    let px = pic.bgra.as_ref();
    let total = (pic.w as usize).saturating_mul(pic.h as usize);
    if total == 0 || px.len() < total * 4 { return fallback_rgb; }
    let step = (total / 96).max(1);
    let (mut sr, mut sg, mut sb, mut sw) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for idx in (0..total).step_by(step) {
        let i = idx * 4;
        let a = px[i + 3] as f64 / 255.0;
        if a < 0.4 { continue; }
        let b = px[i] as f64 / a;
        let g = px[i + 1] as f64 / a;
        let r = px[i + 2] as f64 / a;
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let sat = if mx > 1.0 { (mx - mn) / mx } else { 0.0 };
        let lum = mx / 255.0;
        let w = 0.15 + sat * 2.5 + if (0.20..0.92).contains(&lum) { 0.5 } else { 0.0 };
        sr += r * w;
        sg += g * w;
        sb += b * w;
        sw += w;
    }
    if sw <= 0.1 { return fallback_rgb; }
    let (r, g, b) = ((sr / sw).clamp(0.0, 255.0), (sg / sw).clamp(0.0, 255.0), (sb / sw).clamp(0.0, 255.0));
    let avg = (r + g + b) / 3.0;
    let boost = 1.25;
    let br = (avg + (r - avg) * boost).clamp(24.0, 255.0) as u32;
    let bg = (avg + (g - avg) * boost).clamp(24.0, 255.0) as u32;
    let bb = (avg + (b - avg) * boost).clamp(24.0, 255.0) as u32;
    (br << 16) | (bg << 8) | bb
}

pub(crate) fn with_rounded_clip(c: &Canvas, radius_dip: i32, f: impl FnOnce(*mut GpGraphics)) {
    let rad = c.px(radius_dip) as f32;
    unsafe {
        c.with_graphics(|g| {
            let mut clip: *mut GpPath = ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut clip) == 0 && !clip.is_null() {
                add_round_rect(clip, 0.0, 0.0, c.w as f32, c.h as f32, rad);
                GdipSetClipPath(g, clip, CombineModeReplace);
                f(g);
                GdipResetClip(g);
                GdipDeletePath(clip);
            }
        });
    }
}

pub(crate) fn draw_radial_glow(c: &Canvas, cx: f32, cy: f32, rx: f32, ry: f32, rgb: u32, peak_alpha: u8) {
    if peak_alpha == 0 || rx <= 2.0 || ry <= 2.0 { return; }
    unsafe {
        with_rounded_clip(c, tokens::WIDGET_RADIUS, |g| {
            let mut path: *mut GpPath = ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() { return; }
            GdipAddPathEllipse(path, cx - rx, cy - ry, rx * 2.0, ry * 2.0);
            let mut pgb: *mut GpPathGradient = ptr::null_mut();
            if GdipCreatePathGradientFromPath(path, &mut pgb) == 0 && !pgb.is_null() {
                let center = PointF { X: cx, Y: cy };
                GdipSetPathGradientCenterPoint(pgb, &center);
                GdipSetPathGradientCenterColor(pgb, tokens::argb(rgb, peak_alpha));
                let mut surround = [tokens::argb(rgb, 0)];
                let mut cnt = 1i32;
                GdipSetPathGradientSurroundColorsWithCount(pgb, surround.as_mut_ptr(), &mut cnt);
                let mut blend_factors = [0.0f32, 0.32, 0.72, 1.0];
                let mut blend_pos = [0.0f32, 0.30, 0.65, 1.0];
                GdipSetPathGradientBlend(pgb, blend_factors.as_mut_ptr(), blend_pos.as_mut_ptr(), 4);
                GdipFillPath(g, pgb as *mut GpBrush, path);
                GdipDeleteBrush(pgb as *mut GpBrush);
            }
            GdipDeletePath(path);
        });
    }
}

/// Draws a deep OLED `#0B0C0E` card with optional ambient radial glow and crisp hairline rim.
pub(crate) fn draw_oled_card_bg(
    c: &Canvas,
    pal: &Palette,
    glow_rgb: Option<u32>,
    glow_pos: (f32, f32),
    glow_alpha: u8,
    hover_t: f32,
) {
    if is_high_contrast() {
        c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
        return;
    }
    let stroke = c.px(1).max(1) as f32;
    let rad = c.px(tokens::WIDGET_RADIUS) as f32;
    let (rw, rh) = ((c.w as f32 - stroke).max(1.0), (c.h as f32 - stroke).max(1.0));
    let drew_glass = super::surface::is_transparency_enabled() && c.screen_pos.is_some_and(|(sx, sy)| unsafe {
        super::backdrop::paint_widget_glass(c.bits, c.w, c.h, sx, sy, rad, super::backdrop::STYLE_OLED, &winrust_common::luna::glass_lens::LensStyle::widget_oled())
    });
    if !drew_glass { c.fill_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, tokens::argb(OLED_BG_RGB, 246)); }
    if let Some(rgb) = glow_rgb {
        let boost = (glow_alpha as f32 * (1.0 + hover_t.clamp(0.0, 1.0) * 0.35)).round().clamp(0.0, 180.0) as u8;
        let rx = (c.w as f32 * 0.78).max(48.0);
        let ry = (c.h as f32 * 0.72).max(48.0);
        draw_radial_glow(c, c.w as f32 * glow_pos.0, c.h as f32 * glow_pos.1, rx, ry, rgb, boost);
    }
    let hover = hover_t.clamp(0.0, 1.0);
    if !drew_glass {
        let rim_a = 30u8.saturating_add((hover * 34.0).round() as u8);
        c.stroke_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, stroke, tokens::argb(0xFFFFFF, rim_a));
    } else if hover > 0.01 {
        let rim_a = (hover * 36.0).round() as u8;
        c.stroke_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, stroke, tokens::argb(0xFFFFFF, rim_a));
    }
}

pub(crate) fn draw_h_grad_round_rect(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, c1: u32, c2: u32) {
    if w <= 0.5 || h <= 0.5 { return; }
    unsafe {
        c.with_graphics(|g| {
            let mut path: *mut GpPath = ptr::null_mut();
            let mut br: *mut GpLineGradient = ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                add_round_rect(path, x, y, w, h, r);
                let p1 = PointF { X: x, Y: y + h * 0.5 };
                let p2 = PointF { X: x + w, Y: y + h * 0.5 };
                if GdipCreateLineBrush(&p1, &p2, c1, c2, WrapModeTileFlipXY, &mut br) == 0 && !br.is_null() {
                    GdipFillPath(g, br as *mut GpBrush, path);
                    GdipDeleteBrush(br as *mut GpBrush);
                }
                GdipDeletePath(path);
            }
        });
    }
}

pub(crate) fn draw_uv_bar(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    let segs = [
        (0.00_f32, 0x30D158_u32),
        (0.28, 0xFFD60A),
        (0.55, 0xFF9F0A),
        (0.80, 0xFF453A),
        (1.00, 0xBF5AF2),
    ];
    let r = h * 0.5;
    c.fill_round_rect(x, y, w, h, r, tokens::argb(0x20242C, 255));
    unsafe {
        c.with_graphics(|g| {
            let mut clip: *mut GpPath = ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut clip) == 0 && !clip.is_null() {
                add_round_rect(clip, x, y, w, h, r);
                GdipSetClipPath(g, clip, CombineModeReplace);
                for win in segs.windows(2) {
                    let sx = x + w * win[0].0;
                    let sw = (w * (win[1].0 - win[0].0)).max(1.0) + 0.5;
                    let mut br: *mut GpLineGradient = ptr::null_mut();
                    let p1 = PointF { X: sx, Y: y };
                    let p2 = PointF { X: sx + sw, Y: y };
                    if GdipCreateLineBrush(&p1, &p2, tokens::argb(win[0].1, 255), tokens::argb(win[1].1, 255), WrapModeTileFlipXY, &mut br) == 0 && !br.is_null() {
                        GdipFillRectangle(g, br as *mut GpBrush, sx, y, sw, h);
                        GdipDeleteBrush(br as *mut GpBrush);
                    }
                }
                GdipResetClip(g);
                GdipDeletePath(clip);
            }
        });
    }
}
