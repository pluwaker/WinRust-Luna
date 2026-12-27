//! Anti-aliased wavy bottom border, `Spring1D` pill springs, and GDI+ primitives for Island Pro.

use super::super::*;
use std::f32::consts::PI;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathLine, GdipCreateLineBrush, GdipCreatePen1, GdipDeletePen, GdipDrawArc,
    GdipDrawEllipse, GdipDrawLines, GdipDrawPath, GdipFillEllipse, GdipFillRectangle,
    GpLineGradient, GpPen, PointF, LineCapRound, LineJoinRound, UnitPixel, WrapModeTileFlipX,
    GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
};
use winrust_common::luna::anim::Spring1D;

pub(super) const WAVE_CRIMSON: u32 = rgb(255, 59, 71);
pub(super) const WAVE_AMBER: u32 = rgb(255, 176, 32);
pub(super) const OLED_BG: u32 = rgb(0, 0, 0);
pub(super) const CARD_BG: u32 = rgb(18, 19, 24);
pub(super) const CARD_ALT: u32 = rgb(26, 28, 35);
pub(super) const CARD_LINE: u32 = rgb(40, 42, 52);
pub(super) const FG_WHITE: u32 = rgb(246, 247, 250);
pub(super) const FG_DIM: u32 = rgb(146, 150, 164);
pub(super) const OK_GREEN: u32 = rgb(52, 208, 110);
pub(super) const SKY_BLUE: u32 = rgb(78, 168, 255);
pub(super) const CAPS_YELLOW: u32 = rgb(255, 204, 48);

#[inline]
pub(super) fn argb(c: u32, a: u8) -> u32 {
    ((a as u32) << 24) | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// Critically-damped `Spring1D` pair for pill/dashboard width & height transitions.
#[derive(Clone, Copy, Debug)]
pub(super) struct PillSprings {
    pub(super) w: Spring1D,
    pub(super) h: Spring1D,
}

impl PillSprings {
    pub(super) const fn new(w: f32, h: f32) -> Self {
        Self { w: Spring1D::new(w), h: Spring1D::new(h) }
    }

    pub(super) fn step(&mut self, tw: f32, th: f32, dt_s: f32, animate: bool) -> bool {
        if !animate {
            self.w.snap(tw);
            self.h.snap(th);
            return false;
        }
        self.w.set_target(tw);
        self.h.set_target(th);
        self.w.step(dt_s, 15.0);
        self.h.step(dt_s, 15.0);
        let settled = self.w.is_settled(0.35) && self.h.is_settled(0.35);
        if settled {
            self.w.snap(tw);
            self.h.snap(th);
        }
        !settled
    }
}

/// Pure wave sample generator (in px) along `[x0..=x1]` for testing and GDI+ polyline drawing.
pub(super) fn wave_points(x0: f32, x1: f32, base_y: f32, amp: f32, phase: f32, step: f32) -> Vec<(f32, f32)> {
    let span = (x1 - x0).max(0.0);
    if span <= 1.0 {
        return Vec::new();
    }
    let count = ((span / step.max(2.0)).ceil() as usize).clamp(4, 180);
    let mut out = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let x = x0 + span * t;
        // Taper amplitude smoothly to zero at both ends so the wave meets the pill border seamlessly.
        let env = (t * PI).sin();
        let y = base_y - env * amp * (t * PI * 6.0 + phase * 4.5).sin();
        out.push((x, y));
    }
    out
}

/// Draws the anti-aliased wavy bottom border (crimson while music plays, amber for alerts/reminders, subtle flat at rest).
pub(super) unsafe fn draw_wave_bottom(dc: HDC, w: i32, h: i32, color: u32, amp_px: f32, phase: f32, alpha: u8) {
    let margin = sc(16) as f32;
    let x0 = margin.min(w as f32 * 0.25);
    let x1 = (w as f32 - x0).max(x0 + 1.0);
    let base_y = h as f32 - sc(2).max(2) as f32;
    let pts_f = wave_points(x0, x1, base_y, amp_px.max(0.0), phase, sc(4).max(3) as f32);
    if pts_f.len() < 2 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let pts: Vec<PointF> = pts_f.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
    if amp_px > 0.2 {
        let mut glow: *mut GpPen = null_mut();
        GdipCreatePen1(argb(color, (alpha as u32 * 45 / 100) as u8), sc(5).max(3) as f32, UnitPixel, &mut glow);
        if !glow.is_null() {
            GdipSetPenLineJoin(glow, LineJoinRound);
            GdipSetPenStartCap(glow, LineCapRound);
            GdipSetPenEndCap(glow, LineCapRound);
            GdipDrawLines(g, glow, pts.as_ptr(), pts.len() as i32);
            GdipDeletePen(glow);
        }
    }
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(color, alpha), sc(2).max(1) as f32, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_card(dc: HDC, r: RECT, fill_c: u32, stroke_c: u32, d: f32) {
    round_fill(dc, r, fill_c, d);
    draw_rounded_stroke(dc, r, stroke_c, 1.0, d, 190);
}

pub(super) unsafe fn draw_rounded_stroke(dc: HDC, r: RECT, c: u32, width: f32, d: f32, alpha: u8) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if w <= 1.0 || h <= 1.0 { return; }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let d = d.min(w).min(h).max(0.5);
    let (x, y) = (r.left as f32 + 0.5, r.top as f32 + 0.5);
    let (rw, rh) = ((w - 1.0).max(0.5), (h - 1.0).max(0.5));
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + rw - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + rw - d, y + rh - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + rh - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(c, alpha), width, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipDrawPath(g, pen, path);
        GdipDeletePen(pen);
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_arc_ring(dc: HDC, cx: f32, cy: f32, radius: f32, thick: f32, frac: f32, track_c: u32, fg_c: u32) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let (x, y, d) = (cx - radius, cy - radius, radius * 2.0);
    let mut p_bg: *mut GpPen = null_mut();
    GdipCreatePen1(argb(track_c, 220), thick, UnitPixel, &mut p_bg);
    if !p_bg.is_null() {
        GdipDrawEllipse(g, p_bg, x, y, d, d);
        GdipDeletePen(p_bg);
    }
    let sweep = (frac.clamp(0.0, 1.0) * 360.0).max(0.0);
    if sweep > 1.0 {
        let mut p_fg: *mut GpPen = null_mut();
        GdipCreatePen1(argb(fg_c, 255), thick, UnitPixel, &mut p_fg);
        if !p_fg.is_null() {
            GdipSetPenStartCap(p_fg, LineCapRound);
            GdipSetPenEndCap(p_fg, LineCapRound);
            GdipDrawArc(g, p_fg, x, y, d, d, -90.0, sweep);
            GdipDeletePen(p_fg);
        }
    }
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_arc_span(dc: HDC, cx: f32, cy: f32, radius: f32, thick: f32, start_deg: f32, sweep_deg: f32, c: u32, alpha: u8) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(c, alpha), thick, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawArc(g, pen, cx - radius, cy - radius, radius * 2.0, radius * 2.0, start_deg, sweep_deg);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_circle(dc: HDC, cx: f32, cy: f32, r: f32, c: u32, alpha: u8) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c, alpha), &mut br);
    if !br.is_null() {
        GdipFillEllipse(g, br as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_radial_glow(dc: HDC, cx: f32, cy: f32, max_r: f32, c: u32, peak_alpha: u8) {
    let steps = 18;
    for i in (0..steps).rev() {
        let frac = (i + 1) as f32 / steps as f32;
        let falloff = (1.0 - frac).powf(2.0);
        let a = ((peak_alpha as f32) * (0.04 + 0.14 * falloff)).round() as u8;
        if a > 0 { draw_circle(dc, cx, cy, max_r * frac, c, a); }
    }
}

pub(super) unsafe fn draw_gradient_rect(dc: HDC, r: RECT, top_c: u32, bot_c: u32, d: f32) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        round_fill(dc, r, top_c, d);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let dd = d.min(w).min(h).max(0.5);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, dd, dd, 180.0, 90.0);
    GdipAddPathArc(path, x + w - dd, y, dd, dd, 270.0, 90.0);
    GdipAddPathArc(path, x + w - dd, y + h - dd, dd, dd, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - dd, dd, dd, 90.0, 90.0);
    GdipClosePathFigure(path);
    let (p0, p1) = (PointF { X: x, Y: y }, PointF { X: x + w * 0.4, Y: y + h });
    let mut br: *mut GpLineGradient = null_mut();
    GdipCreateLineBrush(&p0, &p1, argb(top_c, 255), argb(bot_c, 255), WrapModeTileFlipX, &mut br);
    if !br.is_null() {
        GdipFillPath(g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    } else {
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
        round_fill(dc, r, top_c, d);
        return;
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_line(dc: HDC, x0: f32, y0: f32, x1: f32, y1: f32, c: u32, w: f32, alpha: u8) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(c, alpha), w, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let mut path: *mut GpPath = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathLine(path, x0, y0, x1, y1);
        GdipDrawPath(g, pen, path);
        GdipDeletePath(path);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn draw_rainbow_bar(dc: HDC, r: RECT, frac: f32) {
    let colors = [rgb(52, 208, 110), rgb(255, 204, 48), rgb(255, 140, 32), rgb(255, 59, 71), rgb(180, 76, 255)];
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let seg_w = (w / colors.len() as i32).max(1);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    for (i, &c) in colors.iter().enumerate() {
        let mut br: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(c, 235), &mut br);
        let x = r.left + i as i32 * seg_w;
        let sw = if i + 1 == colors.len() { r.right - x } else { seg_w };
        if !br.is_null() {
            GdipFillRectangle(g, br as *mut GpBrush, x as f32, r.top as f32, sw as f32, h as f32);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
    GdipDeleteGraphics(g);
    let mx = r.left + ((w as f32) * frac.clamp(0.0, 1.0)).round() as i32;
    draw_circle(dc, mx as f32, (r.top + r.bottom) as f32 * 0.5, (h as f32 * 0.9).max(3.5), FG_WHITE, 255);
}

pub(super) unsafe fn draw_progress(dc: HDC, r: RECT, frac: f32, track_c: u32, fill_c: u32) {
    let h = (r.bottom - r.top).max(2);
    round_fill(dc, r, track_c, h as f32);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.005 {
        let rw = ((r.right - r.left) as f32 * f).round() as i32;
        round_fill(dc, RECT { right: (r.left + rw.max(h)).min(r.right), ..r }, fill_c, h as f32);
    }
}
