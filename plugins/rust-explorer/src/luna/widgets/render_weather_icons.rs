//! Vector weather icons, location arrow, and shared 5-day temperature range bar primitives.
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use winrust_common::luna::tokens;
use windows_sys::Win32::Graphics::GdiPlus::*;
use super::surface::{Canvas, add_round_rect};

const BAR_COOL_RGB: u32 = 0x6EC6FF;
const BAR_WARM_RGB: u32 = 0xFFBF39;

/// Computes normalized `(start, end, is_dot)` for a day's `[lo, hi]` against the shared 5-day `[all_min, all_max]`.
pub(crate) fn range_bar_bounds(lo: f32, hi: f32, all_min: f32, all_max: f32) -> (f32, f32, bool) {
    let span = all_max - all_min;
    if !span.is_finite() || span.abs() < 0.01 { return (0.5, 0.5, true); }
    let a = ((lo - all_min) / span).clamp(0.0, 1.0);
    let b = ((hi - all_min) / span).clamp(0.0, 1.0);
    (a.min(b), a.max(b), false)
}

fn lerp_rgb(c0: u32, c1: u32, t: f32) -> u32 {
    let f = t.clamp(0.0, 1.0);
    let ch = |sh: u32| -> u32 {
        let a = ((c0 >> sh) & 0xFF) as f32;
        let b = ((c1 >> sh) & 0xFF) as f32;
        (a + (b - a) * f).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

pub(super) unsafe fn fill_round_rect_grad(
    c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32,
    p1: PointF, p2: PointF, c1: u32, c2: u32,
) {
    c.with_graphics(|g| {
        let mut path: *mut GpPath = ptr::null_mut();
        let mut br: *mut GpLineGradient = ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            add_round_rect(path, x, y, w, h, r);
            if GdipCreateLineBrush(&p1, &p2, c1, c2, WrapModeTileFlipXY, &mut br) == 0 && !br.is_null() {
                GdipFillPath(g, br as *mut GpBrush, path);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            GdipDeletePath(path);
        }
    });
}

pub(super) fn draw_location_arrow(c: &Canvas, x: f32, y: f32, sz: f32, argb: u32) {
    let pts = [
        PointF { X: x + sz * 0.92, Y: y + sz * 0.08 },
        PointF { X: x + sz * 0.08, Y: y + sz * 0.46 },
        PointF { X: x + sz * 0.48, Y: y + sz * 0.52 },
        PointF { X: x + sz * 0.54, Y: y + sz * 0.92 },
    ];
    c.fill_poly(&pts, argb);
}

fn draw_cloud(c: &Canvas, cx: f32, cy: f32, s: f32, argb: u32) {
    c.fill_circle(cx - s * 0.24, cy + s * 0.08, s * 0.24, argb);
    c.fill_circle(cx + s * 0.02, cy - s * 0.08, s * 0.30, argb);
    c.fill_circle(cx + s * 0.28, cy + s * 0.10, s * 0.22, argb);
    c.fill_round_rect(cx - s * 0.46, cy + s * 0.04, s * 0.94, s * 0.28, s * 0.14, argb);
}

fn draw_sun(c: &Canvas, cx: f32, cy: f32, s: f32, argb: u32) {
    c.fill_circle(cx, cy, s * 0.24, argb);
    let sw = (s * 0.075).max(1.2);
    for i in 0..8 {
        let ang = (i as f32 * 45.0).to_radians();
        c.draw_line(
            cx + s * 0.34 * ang.cos(), cy + s * 0.34 * ang.sin(),
            cx + s * 0.46 * ang.cos(), cy + s * 0.46 * ang.sin(), sw, argb,
        );
    }
}

pub(super) fn draw_weather_icon(c: &Canvas, cx: f32, cy: f32, sz: f32, code: u16) {
    let cloud_col = tokens::argb(0xF5F7FA, 245);
    let sun_col = tokens::argb(0xFFD166, 255);
    match code {
        0 => draw_sun(c, cx, cy, sz, sun_col),
        1 | 2 => {
            draw_sun(c, cx - sz * 0.16, cy - sz * 0.12, sz * 0.68, sun_col);
            draw_cloud(c, cx + sz * 0.06, cy + sz * 0.08, sz * 0.86, cloud_col);
        }
        45 | 48 => {
            draw_cloud(c, cx, cy - sz * 0.06, sz * 0.86, tokens::argb(0xDCE3EC, 235));
            let sw = (sz * 0.08).max(1.2);
            c.draw_line(cx - sz * 0.34, cy + sz * 0.30, cx + sz * 0.34, cy + sz * 0.30, sw, tokens::argb(0xD8E1EC, 210));
            c.draw_line(cx - sz * 0.24, cy + sz * 0.42, cx + sz * 0.26, cy + sz * 0.42, sw, tokens::argb(0xD8E1EC, 180));
        }
        51..=67 | 80..=82 => {
            draw_cloud(c, cx, cy - sz * 0.08, sz * 0.86, cloud_col);
            let sw = (sz * 0.075).max(1.2);
            let drop = tokens::argb(0x74C7EC, 245);
            for dx in [-0.24_f32, 0.0, 0.24] {
                c.draw_line(cx + sz * dx, cy + sz * 0.26, cx + sz * (dx - 0.08), cy + sz * 0.44, sw, drop);
            }
        }
        71..=77 | 85 | 86 => {
            draw_cloud(c, cx, cy - sz * 0.08, sz * 0.86, cloud_col);
            let dr = (sz * 0.065).max(1.3);
            let snow = tokens::argb(0xE8F3FF, 250);
            for (dx, dy) in [(-0.22_f32, 0.30), (0.0, 0.40), (0.22, 0.30)] {
                c.fill_circle(cx + sz * dx, cy + sz * dy, dr, snow);
            }
        }
        95..=99 => {
            draw_cloud(c, cx, cy - sz * 0.08, sz * 0.86, tokens::argb(0xDCE3EC, 245));
            let bolt = [
                PointF { X: cx + sz * 0.04, Y: cy + sz * 0.14 },
                PointF { X: cx - sz * 0.12, Y: cy + sz * 0.32 },
                PointF { X: cx + sz * 0.02, Y: cy + sz * 0.32 },
                PointF { X: cx - sz * 0.08, Y: cy + sz * 0.50 },
                PointF { X: cx + sz * 0.16, Y: cy + sz * 0.26 },
                PointF { X: cx + sz * 0.02, Y: cy + sz * 0.26 },
            ];
            c.fill_poly(&bolt, tokens::argb(tokens::ACCENT, 255));
        }
        _ => draw_cloud(c, cx, cy + sz * 0.02, sz * 0.92, cloud_col),
    }
}

pub(super) fn draw_temp_bar(c: &Canvas, x: i32, cy: i32, w: i32, lo: f32, hi: f32, all_min: f32, all_max: f32) {
    let h = c.px(4).max(3) as f32;
    let y = cy as f32 - h * 0.5;
    let bw = w.max(8) as f32;
    c.fill_round_rect(x as f32, y, bw, h, h * 0.5, tokens::argb(0x0E141C, 120));
    let (s, e, is_dot) = range_bar_bounds(lo, hi, all_min, all_max);
    if is_dot {
        c.fill_circle(x as f32 + bw * 0.5, cy as f32, h * 0.72, tokens::argb(lerp_rgb(BAR_COOL_RGB, BAR_WARM_RGB, 0.5), 255));
        return;
    }
    let sx = x as f32 + bw * s;
    let sw = (bw * (e - s)).max(h * 1.3).min(bw - (sx - x as f32)).max(h);
    let c1 = tokens::argb(lerp_rgb(BAR_COOL_RGB, BAR_WARM_RGB, s), 255);
    let c2 = tokens::argb(lerp_rgb(BAR_COOL_RGB, BAR_WARM_RGB, e), 255);
    unsafe {
        fill_round_rect_grad(
            c, sx, y, sw, h, h * 0.5,
            PointF { X: sx, Y: cy as f32 }, PointF { X: sx + sw, Y: cy as f32 }, c1, c2,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_range_bar_handles_span_equal_and_clamping() {
        let (s, e, dot) = range_bar_bounds(-2.0, 0.0, -4.0, 4.0);
        assert!(!dot);
        assert!((s - 0.25).abs() < 1e-4 && (e - 0.5).abs() < 1e-4);
        assert_eq!(range_bar_bounds(-3.0, -3.0, -3.0, -3.0), (0.5, 0.5, true));
        assert_eq!(range_bar_bounds(-10.0, 10.0, -4.0, 4.0), (0.0, 1.0, false));
    }
}
