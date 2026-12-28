//! Pure-Rust curved-corner optical glass lens renderer (2x downsample, integer 3-pass blur, PSD silver bevel rim).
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
        Self { tint_rgb: 0x0E0F12, tint_alpha: 138, blur_radius: 8, bezel_px: 20.0, refract_px: 9.0, dispersion: 0.0, rim_strength: 0.96 }
    }
    pub const fn widget_oled() -> Self {
        Self { tint_rgb: 0x090A0C, tint_alpha: 168, blur_radius: 8, bezel_px: 18.0, refract_px: 8.5, dispersion: 0.0, rim_strength: 0.92 }
    }
    pub const fn capsule() -> Self {
        Self { tint_rgb: 0x0C0D10, tint_alpha: 146, blur_radius: 6, bezel_px: 15.0, refract_px: 7.5, dispersion: 0.0, rim_strength: 0.98 }
    }
    pub const fn dock(tint_rgb: u32, bar_alpha: u8) -> Self {
        let raw = 112 + bar_alpha as u32 * 56 / 255;
        let ta = (if raw > 172 { 172 } else { raw }) as u8;
        Self { tint_rgb, tint_alpha: ta, blur_radius: 8, bezel_px: 18.0, refract_px: 9.0, dispersion: 0.0, rim_strength: 1.0 }
    }
    pub const fn island() -> Self {
        Self { tint_rgb: 0x0A0B0D, tint_alpha: 176, blur_radius: 8, bezel_px: 16.0, refract_px: 8.5, dispersion: 0.0, rim_strength: 0.98 }
    }
}

/// Computes a virtual-screen-clamped capture rect `(sx, sy, bw, bh)` and exact local origin `(ox, oy)`.
pub fn capture_bounds(screen_x: i32, screen_y: i32, w: i32, h: i32, margin: i32, virt: [i32; 4]) -> (i32, i32, i32, i32, i32, i32) {
    let ([vx, vy, vw, vh], m) = (virt, margin.max(0));
    let (sx, sy) = ((screen_x - m).max(vx), (screen_y - m).max(vy));
    let (ex, ey) = ((screen_x + w + m).min(vx + vw.max(1)), (screen_y + h + m).min(vy + vh.max(1)));
    (sx, sy, (ex - sx).max(1), (ey - sy).max(1), screen_x - sx, screen_y - sy)
}

/// Exact signed distance and outward unit normal for a rounded box (or top-attached notch when `square_top`).
#[inline]
pub fn rounded_box_sdf(x: f32, y: f32, w: f32, h: f32, radius: f32, square_top: bool) -> (f32, f32, f32) {
    let hw = w * 0.5;
    let r = radius.clamp(0.0, hw.min(if square_top { h } else { h * 0.5 }));
    let cx = x - hw;
    let (qy, cy) = if square_top {
        let (y_top, y_bot) = (-y, y - (h - r));
        if y_bot < 0.0 && y_bot <= y_top { return (y_top, 0.0, -1.0); }
        (y_bot, y_bot)
    } else {
        let cy = y - h * 0.5;
        (cy.abs() - (h * 0.5 - r), cy)
    };
    let qx = cx.abs() - (hw - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    let outside = ox.hypot(oy);
    let d = outside + qx.max(qy).min(0.0) - r;
    let (sx, sy) = (if cx >= 0.0 { 1.0 } else { -1.0 }, if square_top || cy >= 0.0 { 1.0 } else { -1.0 });
    let (nx, ny) = if outside > 1e-4 { ((ox / outside) * sx, (oy / outside) * sy) } else if qx > qy { (sx, 0.0) } else { (0.0, sy) };
    (d, nx, ny)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn downsample_2x(src: &[u32], bw: usize, bh: usize) -> (Vec<u32>, usize, usize) {
    let (dw, dh) = (bw.div_ceil(2), bh.div_ceil(2));
    let mut out = vec![0u32; dw * dh];
    for hy in 0..dh {
        let y0 = (hy * 2).min(bh - 1);
        let (r0, r1, dst_row) = (y0 * bw, (y0 + 1).min(bh - 1) * bw, hy * dw);
        for hx in 0..dw {
            let x0 = (hx * 2).min(bw - 1);
            let x1 = (x0 + 1).min(bw - 1);
            let (p00, p10, p01, p11) = (src[r0 + x0], src[r0 + x1], src[r1 + x0], src[r1 + x1]);
            let r = (((p00 >> 16) & 255) + ((p10 >> 16) & 255) + ((p01 >> 16) & 255) + ((p11 >> 16) & 255) + 2) >> 2;
            let g = (((p00 >> 8) & 255) + ((p10 >> 8) & 255) + ((p01 >> 8) & 255) + ((p11 >> 8) & 255) + 2) >> 2;
            let b = ((p00 & 255) + (p10 & 255) + (p01 & 255) + (p11 & 255) + 2) >> 2;
            out[dst_row + hx] = (r << 16) | (g << 8) | b;
        }
    }
    (out, dw, dh)
}

fn box_blur_pass(src: &[u32], dst: &mut [u32], w: usize, h: usize, r: usize, horiz: bool) {
    if r == 0 { dst.copy_from_slice(src); return; }
    let win = (2 * r + 1) as u32;
    let recip = ((1u32 << 16) + win / 2) / win;
    let div = |s: u32| ((s * recip + (1 << 15)) >> 16).min(255);
    let (outer, inner, stride, step) = if horiz { (h, w, w, 1) } else { (w, h, 1, w) };
    for o in 0..outer {
        let base = o * stride;
        let p0 = src[base];
        let (mut sr, mut sg, mut sb) = (((p0 >> 16) & 255) * (r + 1) as u32, ((p0 >> 8) & 255) * (r + 1) as u32, (p0 & 255) * (r + 1) as u32);
        for i in 1..=r {
            let p = src[base + i.min(inner - 1) * step];
            sr += (p >> 16) & 255; sg += (p >> 8) & 255; sb += p & 255;
        }
        for i in 0..inner {
            dst[base + i * step] = (div(sr) << 16) | (div(sg) << 8) | div(sb);
            let pa = src[base + (i + r + 1).min(inner - 1) * step];
            let pr = src[base + i.saturating_sub(r) * step];
            sr = sr + ((pa >> 16) & 255) - ((pr >> 16) & 255);
            sg = sg + ((pa >> 8) & 255) - ((pr >> 8) & 255);
            sb = sb + (pa & 255) - (pr & 255);
        }
    }
}

#[inline]
fn sample_bilinear(img: &[u32], w: i32, h: i32, x: f32, y: f32) -> (f32, f32, f32) {
    let (fx, fy) = (x.clamp(0.0, (w - 1).max(0) as f32), y.clamp(0.0, (h - 1).max(0) as f32));
    let (x0, y0) = (fx.floor() as i32, fy.floor() as i32);
    let (x1, y1, tx, ty) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1), fx - x0 as f32, fy - y0 as f32);
    let wu = w as usize;
    let (p00, p10) = (img[y0 as usize * wu + x0 as usize], img[y0 as usize * wu + x1 as usize]);
    let (p01, p11) = (img[y1 as usize * wu + x0 as usize], img[y1 as usize * wu + x1 as usize]);
    let ch = |sh: u32| {
        let a = ((p00 >> sh) & 255) as f32;
        let b = ((p01 >> sh) & 255) as f32;
        let top = a + (((p10 >> sh) & 255) as f32 - a) * tx;
        top + ((b + (((p11 >> sh) & 255) as f32 - b) * tx) - top) * ty
    };
    (ch(16), ch(8), ch(0))
}

#[inline]
fn upper_sheen(nx_p: f32, ny_p: f32, rs: f32) -> f32 {
    let diag = (0.50 - 0.14 * (nx_p - 0.5)) - ny_p;
    smoothstep(-0.04, 0.09, diag) * (0.032 + 0.042 * (1.0 - ny_p * 1.45).clamp(0.0, 1.0)) * rs * 255.0
}

#[inline]
fn bevel_spec(inside: f32, nx: f32, ny: f32, bezel: f32, rs: f32) -> (f32, f32) {
    let dir_tl = (-(nx * 0.64 + ny * 0.77)).max(0.0);
    let dir_br = (nx * 0.62 + ny * 0.78).max(0.0);
    let c = (2.0 * (nx * ny).abs()).clamp(0.0, 1.0);
    let c2 = c * c;
    let glint = c2 * c2 * c2 * if nx * ny > 0.0 { 1.0 } else { 0.58 };
    let groove = 1.0 - smoothstep(0.0, 1.25, (inside - 2.9).abs());
    let groove_mul = 1.0 - 0.48 * groove * rs.min(1.0);
    let outer_hair = smoothstep(1.95, 0.35, inside);
    let inner_lip = 1.0 - smoothstep(0.0, 1.05, (inside - 4.6).abs());
    let h_u = (1.0 - (inside - 2.5).max(0.0) / (bezel - 2.5).max(1.0)).clamp(0.0, 1.0);
    let halo = smoothstep(1.8, 4.0, inside) * h_u * h_u * (1.2 - 0.2 * h_u) * (0.28 + 0.56 * dir_tl + 0.44 * dir_br + 0.18 * nx.abs()) * 44.0;
    let hair = outer_hair * (0.26 + 0.58 * dir_tl + 0.44 * dir_br + 0.48 * glint) * 240.0;
    let lip = inner_lip * (0.06 + 0.14 * dir_tl + 0.10 * dir_br) * 255.0;
    (groove_mul, (hair + lip + halo) * rs)
}

/// Renders a luxury dark frosted glass pill lens over `backdrop` (`bw × bh`) aligned so `(0, 0)` maps to `(ox, oy)`.
#[allow(clippy::too_many_arguments)]
pub fn render_lens_at(
    dst: &mut [u32], w: i32, h: i32, backdrop: &[u32], bw: i32, bh: i32,
    ox: f32, oy: f32, radius: f32, square_top: bool, style: &LensStyle,
) {
    if w <= 0 || h <= 0 || bw <= 0 || bh <= 0 || dst.len() < (w * h) as usize || backdrop.len() < (bw * bh) as usize {
        return;
    }
    let (mut blur_a, dw, dh) = downsample_2x(backdrop, bw as usize, bh as usize);
    let br = (style.blur_radius / 2).clamp(0, 12) as usize;
    if br > 0 {
        let mut blur_b = vec![0u32; dw * dh];
        for _ in 0..3 {
            box_blur_pass(&blur_a, &mut blur_b, dw, dh, br, true);
            box_blur_pass(&blur_b, &mut blur_a, dw, dh, br, false);
        }
    }
    let (dwi, dhi) = (dw as i32, dh as i32);
    let (tr, tg, tb) = (((style.tint_rgb >> 16) & 255) as f32, ((style.tint_rgb >> 8) & 255) as f32, (style.tint_rgb & 255) as f32);
    let ta = style.tint_alpha as f32 / 255.0;
    let (inv_ta, t_r, t_g, t_b) = (1.0 - ta, tr * ta, tg * ta, tb * ta);
    let (bezel, wf, hf, inv_w, inv_h) = (style.bezel_px.max(4.0), w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32);
    let (has_disp, rs) = (style.dispersion > 0.001, style.rim_strength);

    for y in 0..h {
        let (row, yf, ny_p) = ((y * w) as usize, y as f32 + 0.5, (y as f32 + 0.5) * inv_h);
        let by_h = (yf + oy) * 0.5 - 0.5;
        for x in 0..w {
            let xf = x as f32 + 0.5;
            let (d, nx, ny) = rounded_box_sdf(xf, yf, wf, hf, radius, square_top);
            let cov = (-d + 0.5).clamp(0.0, 1.0);
            if cov <= 0.001 { dst[row + x as usize] = 0; continue; }
            let inside = (-d).max(0.0);
            let sheen = upper_sheen(xf * inv_w, ny_p, rs);
            if inside > bezel {
                let (blr, blg, blb) = sample_bilinear(&blur_a, dwi, dhi, (xf + ox) * 0.5 - 0.5, by_h);
                let (r, g, b) = ((blr * inv_ta + t_r + sheen).min(255.0), (blg * inv_ta + t_g + sheen).min(255.0), (blb * inv_ta + t_b + sheen).min(255.0));
                dst[row + x as usize] = 0xFF_000000 | (r.round() as u32) << 16 | (g.round() as u32) << 8 | b.round() as u32;
                continue;
            }
            let u = (1.0 - inside / bezel).clamp(0.0, 1.0);
            let shift = u * u * (1.85 - 0.85 * u) * style.refract_px;
            let sharp_mix = (u * u * 0.82).clamp(0.0, 0.72);
            let (blr, blg, blb) = sample_bilinear(&blur_a, dwi, dhi, (xf + ox - nx * shift * 0.45) * 0.5 - 0.5, (yf + oy - ny * shift * 0.45) * 0.5 - 0.5);
            let (sr, sg, sb) = if sharp_mix <= 0.001 {
                (blr, blg, blb)
            } else if has_disp {
                let disp = style.dispersion * u;
                let (r0, _, _) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift * (1.0 + disp), yf + oy - ny * shift * (1.0 + disp));
                let (_, g0, _) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift, yf + oy - ny * shift);
                let (_, _, b0) = sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift * (1.0 - disp), yf + oy - ny * shift * (1.0 - disp));
                (r0, g0, b0)
            } else {
                sample_bilinear(backdrop, bw, bh, xf + ox - nx * shift, yf + oy - ny * shift)
            };
            let rim_ta = ta * (1.0 - 0.16 * u * u);
            let (groove_mul, bevel_s) = bevel_spec(inside, nx, ny, bezel, rs);
            let spec = bevel_s + sheen;
            let r = (((blr + (sr - blr) * sharp_mix) * (1.0 - rim_ta) + tr * rim_ta) * groove_mul + spec).min(255.0);
            let g = (((blg + (sg - blg) * sharp_mix) * (1.0 - rim_ta) + tg * rim_ta) * groove_mul + spec).min(255.0);
            let b = (((blb + (sb - blb) * sharp_mix) * (1.0 - rim_ta) + tb * rim_ta) * groove_mul + spec).min(255.0);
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
