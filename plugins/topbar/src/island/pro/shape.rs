//! Wavy bottom-edge silhouette path, inset OLED body fill, and glowing bottom rim for Island Pro.

use super::super::*;
use super::{enabled, monitors, wave};
use std::f32::consts::PI;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathLine, GdipCreatePen1, GdipDeletePen, GdipDrawLines, GdipSetPenEndCap,
    GdipSetPenLineJoin, GdipSetPenStartCap, GpPen, LineCapRound, LineJoinRound, PointF, UnitPixel,
};

pub(in crate::island) const OLED_BG: u32 = wave::OLED_BG;

/// Extracts a vibrant dominant color (as COLORREF) from RGB cover samples, or `None` if monochrome.
pub(in crate::island) fn pick_vibrant_rgb(samples: &[(u8, u8, u8)]) -> Option<u32> {
    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
    for &(r, g, b) in samples {
        let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = rf.max(gf).max(bf);
        let delta = max - rf.min(gf).min(bf);
        if max < 0.14 || delta < 1e-4 { continue; }
        let sat = delta / max;
        if sat < 0.18 { continue; }
        let hue = if (max - rf).abs() < 1e-4 {
            ((gf - bf) / delta).rem_euclid(6.0)
        } else if (max - gf).abs() < 1e-4 {
            (bf - rf) / delta + 2.0
        } else {
            (rf - gf) / delta + 4.0
        };
        let bin = ((hue * 2.0).floor() as usize).min(11);
        let w = sat * sat * (0.35 + 0.65 * max);
        bins[bin].0 += w;
        bins[bin].1 += rf * 255.0 * w;
        bins[bin].2 += gf * 255.0 * w;
        bins[bin].3 += bf * 255.0 * w;
    }
    let &(sw, sr, sg, sb) = bins.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if sw <= 0.0 { return None; }
    let (mut ar, mut ag, mut ab) = (sr / sw, sg / sw, sb / sw);
    let hi = ar.max(ag).max(ab);
    if hi > 1.0 && hi < 185.0 {
        let k = (215.0 / hi).min(2.4);
        (ar, ag, ab) = (ar * k, ag * k, ab * k);
    }
    Some(rgb(ar.round().clamp(0.0, 255.0) as u8, ag.round().clamp(0.0, 255.0) as u8, ab.round().clamp(0.0, 255.0) as u8))
}

/// Resolves the music wave/glow COLORREF according to `WaveColorMode` (`Accent`, `Cover`, or `Custom`).
pub(in crate::island) unsafe fn resolve_music_wave_color(accent: u32, m: Option<&crate::quick::Media>) -> u32 {
    use winrust_common::luna::media_prefs::WaveColorMode;
    match crate::luna::media_source::island_wave_mode() {
        WaveColorMode::Accent => accent,
        WaveColorMode::Cover => m.and_then(|md| luna_view::cover_accent_color(&md.track_key, &md.cover_file)).unwrap_or(accent),
        WaveColorMode::Custom => crate::luna::media_source::island_wave_color_ref(),
    }
}

/// Returns `(color, amp_px, phase, alpha)` when the Island Pro bottom silhouette edge should undulate.
pub(in crate::island) unsafe fn active_wave(lh: f32, m: Option<&crate::quick::Media>, alert: bool, phase: f32, accent: u32) -> Option<(u32, f32, f32, u8)> {
    if !enabled() || alert || !crate::luna::media_source::island_wave() {
        return None;
    }
    let playing = m.is_some_and(|x| x.playing);
    if lh > 120.0 {
        return playing.then(|| {
            let amp = (sc(5).max(4) as f32) * (0.72 + 0.28 * (phase * 3.8).sin().abs());
            (resolve_music_wave_color(accent, m), amp, phase, 240)
        });
    }
    if lh >= 18.0 {
        let snap = monitors::snapshot();
        let kind = monitors::pick_pill(&snap, now(), playing, crate::luna::media_source::island_idle_pill());
        return match kind {
            monitors::PillKind::Music => {
                let amp = (sc(4).max(3) as f32) * (0.72 + 0.28 * (phase * 3.8).sin().abs());
                Some((resolve_music_wave_color(accent, m), amp, phase, 240))
            }
            monitors::PillKind::Reminder => {
                let amp = (sc(3).max(3) as f32) * (0.65 + 0.35 * (phase * 2.5).sin().abs());
                Some((wave::WAVE_AMBER, amp, phase, 230))
            }
            monitors::PillKind::Timer => {
                let amp = (sc(2).max(2) as f32) * (0.70 + 0.30 * (phase * 2.0).sin().abs());
                Some((wave::WAVE_AMBER, amp, phase, 210))
            }
            _ => None,
        };
    }
    None
}

/// Pure wavy bottom-edge sample generator along `[x0..=x1]` tapering with C1 continuity at both ends.
pub(super) fn wavy_bottom_points(x0: f32, x1: f32, bot_base: f32, amp: f32, phase: f32, step: f32) -> Vec<(f32, f32)> {
    let span = (x1 - x0).max(0.0);
    if span <= 1.0 {
        return Vec::new();
    }
    let cycles = (span / sc(88).max(40) as f32).clamp(2.2, 6.0);
    let count = ((span / step.max(2.0)).ceil() as usize).clamp(16, 240);
    let mut out = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let x = x0 + span * t;
        // C1 smooth taper to 0 at both corners; clamp >= 0 so f32 PI rounding never yields NaN from powf.
        let env = (t * PI).sin().max(0.0).powf(1.4);
        let s = ((t * PI * 2.0 * cycles + phase * 4.2).sin()
            + 0.28 * (t * PI * 3.6 * cycles - phase * 2.6).sin())
            / 1.28;
        let y = bot_base + env * amp * s;
        out.push((x, y));
    }
    out
}

fn corner_and_base(x: f32, y: f32, w: f32, h: f32, d: f32, amp: f32) -> (f32, f32, f32, f32) {
    let bot_base = (y + h - amp - 2.0).max(y + 4.0);
    let eff_h = (bot_base - y).max(2.0);
    let dd = if crate::style().square() { 0.5 } else { d.min(w).min(eff_h).max(0.5) };
    (bot_base, dd, x + dd * 0.5, x + w - dd * 0.5)
}

unsafe fn build_wavy_path(x: f32, y: f32, w: f32, h: f32, d: f32, square_top: bool, amp: f32, phase: f32) -> *mut GpPath {
    let (bot_base, dd, wx0, wx1) = corner_and_base(x, y, w, h, d, amp);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() {
        return null_mut();
    }
    if square_top {
        GdipAddPathLine(path, x, y, x + w, y);
    } else {
        GdipAddPathArc(path, x, y, dd, dd, 180.0, 90.0);
        GdipAddPathArc(path, x + w - dd, y, dd, dd, 270.0, 90.0);
    }
    // Bottom-right arc curves down to (wx1, bot_base).
    GdipAddPathArc(path, x + w - dd, bot_base - dd, dd, dd, 0.0, 90.0);
    // Undulating bottom edge reversed right-to-left (wx1 -> wx0) to close cleanly into bottom-left arc.
    let pts = wavy_bottom_points(wx0, wx1, bot_base, amp, phase, 2.5);
    for seg in pts.windows(2).rev() {
        GdipAddPathLine(path, seg[1].0, seg[1].1, seg[0].0, seg[0].1);
    }
    GdipAddPathArc(path, x, bot_base - dd, dd, dd, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn fill_path(dc: HDC, path: *mut GpPath, argb: u32) {
    if path.is_null() {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut br: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb, &mut br);
        if !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipDeleteGraphics(g);
    }
    GdipDeletePath(path);
}

/// Fills the anti-aliased wavy silhouette mask in white (transparent below wave troughs/crests).
pub(in crate::island) unsafe fn fill_wavy_mask(dc: HDC, w: i32, h: i32, d: f32, square_top: bool, amp: f32, phase: f32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let path = build_wavy_path(0.0, 0.0, w as f32, h as f32, d, square_top, amp, phase);
    fill_path(dc, path, 0xFFFF_FFFF);
}

/// Fills the inset dark OLED island body following the exact same undulating bottom contour.
#[allow(clippy::too_many_arguments)]
pub(in crate::island) unsafe fn fill_wavy_body(
    dc: HDC,
    w: i32,
    h: i32,
    d: f32,
    square_top: bool,
    inset: f32,
    argb: u32,
    amp: f32,
    phase: f32,
) {
    let bw = w as f32 - 2.0 * inset;
    let (iy, ih) = if square_top { (0.0, h as f32 - inset) } else { (inset, h as f32 - 2.0 * inset) };
    if bw <= 0.0 || ih <= 0.0 {
        return;
    }
    let path = build_wavy_path(inset, iy, bw, ih, (d - 2.0 * inset).max(1.0), square_top, amp, phase);
    fill_path(dc, path, argb);
}

/// Strokes the glowing crimson/amber rim right along the undulating bottom silhouette boundary.
#[allow(clippy::too_many_arguments)]
pub(in crate::island) unsafe fn stroke_wavy_edge(
    dc: HDC,
    w: i32,
    h: i32,
    d: f32,
    _square_top: bool,
    inset: f32,
    color: u32,
    amp: f32,
    phase: f32,
    alpha: u8,
) {
    let (bot_base, _dd, wx0, wx1) = corner_and_base(0.0, 0.0, w as f32, h as f32, d, amp);
    let pts_f = wavy_bottom_points(wx0, wx1, bot_base - inset, amp, phase, 2.5);
    if pts_f.len() < 2 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);

    // Soft bloom shifted slightly upward into the dark OLED body.
    let glow_pts: Vec<PointF> = pts_f.iter().map(|&(x, y)| PointF { X: x, Y: y - 1.5 }).collect();
    let mut glow: *mut GpPen = null_mut();
    GdipCreatePen1(wave::argb(color, (alpha as u32 * 38 / 100) as u8), sc(6).max(4) as f32, UnitPixel, &mut glow);
    if !glow.is_null() {
        GdipSetPenLineJoin(glow, LineJoinRound);
        GdipSetPenStartCap(glow, LineCapRound);
        GdipSetPenEndCap(glow, LineCapRound);
        GdipDrawLines(g, glow, glow_pts.as_ptr(), glow_pts.len() as i32);
        GdipDeletePen(glow);
    }

    // Crisp luminous stroke hugging the wavy silhouette edge itself.
    let rim_pts: Vec<PointF> = pts_f.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(wave::argb(color, alpha), sc(2).max(2) as f32, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawLines(g, pen, rim_pts.as_ptr(), rim_pts.len() as i32);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}
