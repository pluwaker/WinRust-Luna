//! Pure-Rust curved-corner optical Liquid Glass lens renderer (3-pass blur, convex SDF refraction, chromatic dispersion, Fresnel rim).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    UI::WindowsAndMessaging::{
        GetSystemMetrics, IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetWindowDisplayAffinity,
    },
};

/// Optical parameters for a curved-corner Liquid Glass lens surface.
#[derive(Clone, Copy, Debug)]
pub struct LensStyle {
    pub tint_rgb: u32,
    pub tint_alpha: u8,
    pub blur_radius: i32,
    pub bezel_px: f32,
    pub refract_px: f32,
    pub dispersion: f32,
    pub rim_strength: f32,
}

impl LensStyle {
    pub const fn widget_glass() -> Self {
        Self { tint_rgb: 0x12141C, tint_alpha: 104, blur_radius: 7, bezel_px: 28.0, refract_px: 14.0, dispersion: 0.28, rim_strength: 0.95 }
    }
    pub const fn widget_oled() -> Self {
        Self { tint_rgb: 0x0B0C10, tint_alpha: 136, blur_radius: 6, bezel_px: 26.0, refract_px: 13.0, dispersion: 0.26, rim_strength: 0.92 }
    }
    pub const fn capsule() -> Self {
        Self { tint_rgb: 0x0E1016, tint_alpha: 122, blur_radius: 5, bezel_px: 18.0, refract_px: 10.0, dispersion: 0.26, rim_strength: 0.95 }
    }
    pub const fn dock(tint_rgb: u32, bar_alpha: u8) -> Self {
        let raw = 82 + bar_alpha as u32 * 58 / 255;
        let ta = (if raw > 140 { 140 } else { raw }) as u8;
        Self { tint_rgb, tint_alpha: ta, blur_radius: 6, bezel_px: 26.0, refract_px: 14.0, dispersion: 0.28, rim_strength: 1.0 }
    }
    pub const fn island() -> Self {
        Self { tint_rgb: 0x0B0C10, tint_alpha: 144, blur_radius: 6, bezel_px: 24.0, refract_px: 13.0, dispersion: 0.28, rim_strength: 0.96 }
    }
}

/// Computes a virtual-screen-clamped capture rect `(sx, sy, bw, bh)` and exact local origin `(ox, oy)`
/// such that `sx + ox == screen_x` and `sy + oy == screen_y` even when flush against screen edges.
pub fn capture_bounds(screen_x: i32, screen_y: i32, w: i32, h: i32, margin: i32, virt: [i32; 4]) -> (i32, i32, i32, i32, i32, i32) {
    let [vx, vy, vw, vh] = virt;
    let m = margin.max(0);
    let (vr, vb) = (vx + vw.max(1), vy + vh.max(1));
    let sx = (screen_x - m).max(vx);
    let sy = (screen_y - m).max(vy);
    let ex = (screen_x + w + m).min(vr);
    let ey = (screen_y + h + m).min(vb);
    let bw = (ex - sx).max(1);
    let bh = (ey - sy).max(1);
    (sx, sy, bw, bh, screen_x - sx, screen_y - sy)
}

/// Exact signed distance and outward unit normal for a rounded box (or top-attached notch when `square_top`).
#[inline]
pub fn rounded_box_sdf(x: f32, y: f32, w: f32, h: f32, radius: f32, square_top: bool) -> (f32, f32, f32) {
    let hw = w * 0.5;
    let r = radius.clamp(0.0, hw.min(if square_top { h } else { h * 0.5 }));
    let cx = x - hw;
    let (qy_len, cy) = if square_top {
        let y_top = -y;
        let y_bot = y - (h - r);
        if y_bot >= 0.0 || y_bot > y_top {
            (h - r, y - (h - r))
        } else {
            return (y_top, 0.0, -1.0);
        }
    } else {
        (h * 0.5 - r, y - h * 0.5)
    };
    let (qx, qy) = if square_top {
        (cx.abs() - (hw - r), cy)
    } else {
        (cx.abs() - (hw - r), cy.abs() - qy_len)
    };
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    let outside = ox.hypot(oy);
    let inside = qx.max(qy).min(0.0);
    let d = outside + inside - r;
    let (sx, sy) = (if cx >= 0.0 { 1.0 } else { -1.0 }, if square_top || cy >= 0.0 { 1.0 } else { -1.0 });
    let (nx, ny) = if outside > 1e-4 {
        ((ox / outside) * sx, (oy / outside) * sy)
    } else if qx > qy {
        (sx, 0.0)
    } else {
        (0.0, sy)
    };
    (d, nx, ny)
}

fn box_blur_pass(src: &[u32], dst: &mut [u32], w: usize, h: usize, r: usize, horiz: bool) {
    if r == 0 { dst.copy_from_slice(src); return; }
    let inv = 1.0 / (2 * r + 1) as f32;
    if horiz {
        for y in 0..h {
            let row = y * w;
            let p0 = src[row];
            let (mut sr, mut sg, mut sb) = (((p0 >> 16) & 255) * (r + 1) as u32, ((p0 >> 8) & 255) * (r + 1) as u32, (p0 & 255) * (r + 1) as u32);
            for i in 1..=r {
                let p = src[row + i.min(w - 1)];
                sr += (p >> 16) & 255; sg += (p >> 8) & 255; sb += p & 255;
            }
            for x in 0..w {
                dst[row + x] = (((sr as f32 * inv) as u32) << 16) | (((sg as f32 * inv) as u32) << 8) | (sb as f32 * inv) as u32;
                let pa = src[row + (x + r + 1).min(w - 1)];
                let pr = src[row + x.saturating_sub(r)];
                sr = sr + ((pa >> 16) & 255) - ((pr >> 16) & 255);
                sg = sg + ((pa >> 8) & 255) - ((pr >> 8) & 255);
                sb = sb + (pa & 255) - (pr & 255);
            }
        }
    } else {
        for x in 0..w {
            let p0 = src[x];
            let (mut sr, mut sg, mut sb) = (((p0 >> 16) & 255) * (r + 1) as u32, ((p0 >> 8) & 255) * (r + 1) as u32, (p0 & 255) * (r + 1) as u32);
            for i in 1..=r {
                let p = src[i.min(h - 1) * w + x];
                sr += (p >> 16) & 255; sg += (p >> 8) & 255; sb += p & 255;
            }
            for y in 0..h {
                dst[y * w + x] = (((sr as f32 * inv) as u32) << 16) | (((sg as f32 * inv) as u32) << 8) | (sb as f32 * inv) as u32;
                let pa = src[(y + r + 1).min(h - 1) * w + x];
                let pr = src[y.saturating_sub(r) * w + x];
                sr = sr + ((pa >> 16) & 255) - ((pr >> 16) & 255);
                sg = sg + ((pa >> 8) & 255) - ((pr >> 8) & 255);
                sb = sb + (pa & 255) - (pr & 255);
            }
        }
    }
}

#[inline]
fn sample_bilinear(img: &[u32], w: i32, h: i32, x: f32, y: f32) -> (f32, f32, f32) {
    let fx = x.clamp(0.0, (w - 1).max(0) as f32);
    let fy = y.clamp(0.0, (h - 1).max(0) as f32);
    let (x0, y0) = (fx.floor() as i32, fy.floor() as i32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let wu = w as usize;
    let p00 = img[y0 as usize * wu + x0 as usize];
    let p10 = img[y0 as usize * wu + x1 as usize];
    let p01 = img[y1 as usize * wu + x0 as usize];
    let p11 = img[y1 as usize * wu + x1 as usize];
    let ch = |sh: u32| {
        let top = ((p00 >> sh) & 255) as f32 + (((p10 >> sh) & 255) as f32 - ((p00 >> sh) & 255) as f32) * tx;
        let bot = ((p01 >> sh) & 255) as f32 + (((p11 >> sh) & 255) as f32 - ((p01 >> sh) & 255) as f32) * tx;
        top + (bot - top) * ty
    };
    (ch(16), ch(8), ch(0))
}

/// Renders an optical curved-corner glass lens over `backdrop` (`bw × bh`) aligned so `(0, 0)` maps to `(ox, oy)`.
#[allow(clippy::too_many_arguments)]
pub fn render_lens_at(
    dst: &mut [u32],
    w: i32,
    h: i32,
    backdrop: &[u32],
    bw: i32,
    bh: i32,
    ox: f32,
    oy: f32,
    radius: f32,
    square_top: bool,
    style: &LensStyle,
) {
    if w <= 0 || h <= 0 || bw <= 0 || bh <= 0 || dst.len() < (w * h) as usize || backdrop.len() < (bw * bh) as usize {
        return;
    }
    let (bwu, bhu) = (bw as usize, bh as usize);
    let mut blur_a = vec![0u32; bwu * bhu];
    let mut blur_b = vec![0u32; bwu * bhu];
    let br = style.blur_radius.clamp(0, 14) as usize;
    box_blur_pass(backdrop, &mut blur_b, bwu, bhu, br, true);
    box_blur_pass(&blur_b, &mut blur_a, bwu, bhu, br, false);
    box_blur_pass(&blur_a, &mut blur_b, bwu, bhu, br, true);
    box_blur_pass(&blur_b, &mut blur_a, bwu, bhu, br, false);

    let (tr, tg, tb) = (((style.tint_rgb >> 16) & 255) as f32, ((style.tint_rgb >> 8) & 255) as f32, (style.tint_rgb & 255) as f32);
    let ta = style.tint_alpha as f32 / 255.0;
    let bezel = style.bezel_px.max(4.0);
    let (wf, hf) = (w as f32, h as f32);

    for y in 0..h {
        let row = (y * w) as usize;
        let yf = y as f32 + 0.5;
        for x in 0..w {
            let xf = x as f32 + 0.5;
            let (d, nx, ny) = rounded_box_sdf(xf, yf, wf, hf, radius, square_top);
            let cov = (-d + 0.5).clamp(0.0, 1.0);
            if cov <= 0.001 { dst[row + x as usize] = 0; continue; }

            let inside = (-d).max(0.0);
            let u = (1.0 - inside / bezel).clamp(0.0, 1.0);
            let bend = u * u * (2.2 - 0.7 * u);
            let shift = bend * style.refract_px;
            let sharp_mix = (u * u * 1.15).clamp(0.0, 0.94);

            let (blr, blg, blb) = sample_bilinear(&blur_a, bw, bh, xf + ox - nx * shift * 0.45, yf + oy - ny * shift * 0.45);
            let disp = style.dispersion * u;
            let (sr, _, _) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift * (1.0 + disp), yf + oy - ny * shift * (1.0 + disp));
            let (_, sg, _) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift, yf + oy - ny * shift);
            let (_, _, sb) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift * (1.0 - disp), yf + oy - ny * shift * (1.0 - disp));

            let rim_thin = 1.0 - 0.30 * u * u;
            let mut r = (blr + (sr - blr) * sharp_mix) * (1.0 - ta * rim_thin) + tr * ta * rim_thin;
            let mut g = (blg + (sg - blg) * sharp_mix) * (1.0 - ta * rim_thin) + tg * ta * rim_thin;
            let mut b = (blb + (sb - blb) * sharp_mix) * (1.0 - ta * rim_thin) + tb * ta * rim_thin;

            let dir_tl = (-(nx * 0.62 + ny * 0.78)).max(0.0);
            let dir_br = (nx * 0.55 + ny * 0.83).max(0.0);
            let edge = (1.0 - inside / 2.2).clamp(0.0, 1.0);
            let bezel_glow = (u * u * u) * (0.28 + 0.72 * dir_tl + 0.38 * dir_br);
            let spec = (edge * (0.34 + 0.52 * dir_tl + 0.24 * dir_br) + bezel_glow * 0.14) * style.rim_strength * 255.0;
            r = (r + spec).min(255.0);
            g = (g + spec).min(255.0);
            b = (b + spec * 1.03).min(255.0);

            if (1.2..=2.4).contains(&inside) {
                let dark = 1.0 - 0.10 * (1.0 - dir_tl);
                r *= dark; g *= dark; b *= dark;
            }
            let a = (cov * 255.0).round() as u32;
            dst[row + x as usize] = (a << 24) | ((r * cov).round() as u32) << 16 | ((g * cov).round() as u32) << 8 | (b * cov).round() as u32;
        }
    }
}

/// Renders an optical curved-corner glass lens over `backdrop` (`bw × bh` with symmetric `margin` around `0..w × 0..h`).
#[allow(clippy::too_many_arguments)]
pub fn render_lens(
    dst: &mut [u32], w: i32, h: i32, backdrop: &[u32], bw: i32, bh: i32,
    margin: i32, radius: f32, square_top: bool, style: &LensStyle,
) {
    render_lens_at(dst, w, h, backdrop, bw, bh, margin as f32, margin as f32, radius, square_top, style);
}

/// Captures `(sx, sy, bw, bh)` from the screen while excluding visible `exclude` windows via `WDA_EXCLUDEFROMCAPTURE`.
pub unsafe fn capture_screen_excluding(exclude: &[HWND], sx: i32, sy: i32, bw: i32, bh: i32) -> Option<Vec<u32>> {
    if bw <= 0 || bh <= 0 { return None; }
    let vis: Vec<HWND> = exclude.iter().copied().filter(|&h| !h.is_null() && IsWindowVisible(h) != 0).collect();
    for &h in &vis { SetWindowDisplayAffinity(h, 0x11); }
    if !vis.is_empty() { DwmFlush(); }
    let scr = GetDC(null_mut());
    let out = if !scr.is_null() {
        let dc = CreateCompatibleDC(scr);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut cap_bits = null_mut();
        let bmp = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut cap_bits, null_mut(), 0);
        let px = if !dc.is_null() && !bmp.is_null() && !cap_bits.is_null() {
            let old = SelectObject(dc, bmp);
            BitBlt(dc, 0, 0, bw, bh, scr, sx, sy, SRCCOPY);
            GdiFlush();
            let v = std::slice::from_raw_parts(cap_bits as *const u32, (bw * bh) as usize).to_vec();
            SelectObject(dc, old);
            Some(v)
        } else { None };
        if !bmp.is_null() { DeleteObject(bmp); }
        if !dc.is_null() { DeleteDC(dc); }
        ReleaseDC(null_mut(), scr);
        px
    } else { None };
    for &h in &vis { SetWindowDisplayAffinity(h, 0); }
    out
}

/// Captures behind `(screen_x, screen_y, w, h)` excluding `exclude` and renders a curved-corner lens into `bits`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_screen_glass_behind(
    exclude: &[HWND], bits: *mut u32, w: i32, h: i32, screen_x: i32, screen_y: i32,
    radius: f32, square_top: bool, style: &LensStyle,
) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let margin = (style.refract_px.ceil() as i32 + style.blur_radius).clamp(6, 28);
    let virt = [GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)];
    let (sx, sy, bw, bh, ox, oy) = capture_bounds(screen_x, screen_y, w, h, margin, virt);
    let Some(backdrop) = capture_screen_excluding(exclude, sx, sy, bw, bh) else { return false };
    let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    render_lens_at(dst, w, h, &backdrop, bw, bh, ox as f32, oy as f32, radius, square_top, style);
    true
}

/// Captures the backdrop behind `(screen_x, screen_y, w, h)` and renders a curved-corner lens into `bits`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_screen_glass(
    bits: *mut u32, w: i32, h: i32, screen_x: i32, screen_y: i32,
    radius: f32, square_top: bool, style: &LensStyle,
) -> bool {
    paint_screen_glass_behind(&[], bits, w, h, screen_x, screen_y, radius, square_top, style)
}
