//! Pure-Rust curved-corner optical Liquid Glass lens renderer (3-pass blur, convex SDF refraction, chromatic dispersion, Fresnel rim).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN},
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
        Self { tint_rgb: 0x12141C, tint_alpha: 118, blur_radius: 7, bezel_px: 26.0, refract_px: 12.0, dispersion: 0.24, rim_strength: 0.90 }
    }
    pub const fn widget_oled() -> Self {
        Self { tint_rgb: 0x0B0C10, tint_alpha: 168, blur_radius: 6, bezel_px: 24.0, refract_px: 11.0, dispersion: 0.22, rim_strength: 0.85 }
    }
    pub const fn capsule() -> Self {
        Self { tint_rgb: 0x0E1016, tint_alpha: 145, blur_radius: 5, bezel_px: 16.0, refract_px: 8.5, dispersion: 0.22, rim_strength: 0.92 }
    }
    pub const fn dock(tint_rgb: u32, bar_alpha: u8) -> Self {
        let raw = bar_alpha as u32 * 58 / 100;
        let ta = (if raw < 72 { 72 } else if raw > 185 { 185 } else { raw }) as u8;
        Self { tint_rgb, tint_alpha: ta, blur_radius: 7, bezel_px: 22.0, refract_px: 11.0, dispersion: 0.24, rim_strength: 0.95 }
    }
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
            let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
            let p0 = src[row];
            let (r0, g0, b0) = ((p0 >> 16) & 255, (p0 >> 8) & 255, p0 & 255);
            sr += r0 * (r + 1) as u32; sg += g0 * (r + 1) as u32; sb += b0 * (r + 1) as u32;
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
            let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
            let p0 = src[x];
            let (r0, g0, b0) = ((p0 >> 16) & 255, (p0 >> 8) & 255, p0 & 255);
            sr += r0 * (r + 1) as u32; sg += g0 * (r + 1) as u32; sb += b0 * (r + 1) as u32;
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
    let (wu, hu) = (w as usize, 1usize);
    let p00 = img[y0 as usize * wu + x0 as usize * hu];
    let p10 = img[y0 as usize * wu + x1 as usize];
    let p01 = img[y1 as usize * wu + x0 as usize];
    let p11 = img[y1 as usize * wu + x1 as usize];
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let ch = |sh: u32| {
        let top = lerp(((p00 >> sh) & 255) as f32, ((p10 >> sh) & 255) as f32, tx);
        let bot = lerp(((p01 >> sh) & 255) as f32, ((p11 >> sh) & 255) as f32, tx);
        lerp(top, bot, ty)
    };
    (ch(16), ch(8), ch(0))
}

/// Renders an optical curved-corner glass lens over `backdrop` (`bw × bh` with `margin` around `0..w × 0..h`) into `dst` (premultiplied BGRA).
#[allow(clippy::too_many_arguments)]
pub fn render_lens(
    dst: &mut [u32],
    w: i32,
    h: i32,
    backdrop: &[u32],
    bw: i32,
    bh: i32,
    margin: i32,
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
    let inv_ta = 1.0 - ta;
    let bezel = style.bezel_px.max(4.0);
    let mf = margin as f32;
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

            // Sample blurred interior + chromatically dispersed sharp refracted rim pulled inward along (-nx, -ny).
            let bx = xf + mf - nx * shift * 0.45;
            let by = yf + mf - ny * shift * 0.45;
            let (blr, blg, blb) = sample_bilinear(&blur_a, bw, bh, bx, by);
            let disp = style.dispersion * u;
            let (sr, _, _) = sample_bilinear(backdrop, bw, bh, xf + mf - nx * shift * (1.0 + disp), yf + mf - ny * shift * (1.0 + disp));
            let (_, sg, _) = sample_bilinear(backdrop, bw, bh, xf + mf - nx * shift, yf + mf - ny * shift);
            let (_, _, sb) = sample_bilinear(backdrop, bw, bh, xf + mf - nx * shift * (1.0 - disp), yf + mf - ny * shift * (1.0 - disp));

            let mut r = blr + (sr - blr) * sharp_mix;
            let mut g = blg + (sg - blg) * sharp_mix;
            let mut b = blb + (sb - blb) * sharp_mix;

            // Glass tint (slightly lighter near the refracting rim so the lens thickness reads cleanly).
            let rim_thin = 1.0 - 0.30 * u * u;
            r = r * (1.0 - ta * rim_thin) + tr * ta * rim_thin;
            g = g * (1.0 - ta * rim_thin) + tg * ta * rim_thin;
            b = b * (1.0 - ta * rim_thin) + tb * ta * rim_thin;

            // Dual Fresnel specular highlight (top-left light + opposing bottom-right caustic edge).
            let dir_tl = (-(nx * 0.62 + ny * 0.78)).max(0.0);
            let dir_br = (nx * 0.55 + ny * 0.83).max(0.0);
            let edge = (1.0 - inside / 2.2).clamp(0.0, 1.0);
            let bezel_glow = (u * u * u) * (0.28 + 0.72 * dir_tl + 0.38 * dir_br);
            let spec = (edge * (0.34 + 0.52 * dir_tl + 0.24 * dir_br) + bezel_glow * 0.14) * style.rim_strength * 255.0;
            r = (r + spec).min(255.0);
            g = (g + spec).min(255.0);
            b = (b + spec * 1.03).min(255.0);

            // Subtle inner dark hairline for optical depth.
            let dark_band = if inside >= 1.2 && inside <= 2.4 { 0.10 * (1.0 - dir_tl) } else { 0.0 };
            r *= 1.0 - dark_band; g *= 1.0 - dark_band; b *= 1.0 - dark_band;

            let _ = inv_ta;
            let a = (cov * 255.0).round() as u32;
            let rp = (r * cov).round() as u32;
            let gp = (g * cov).round() as u32;
            let bp = (b * cov).round() as u32;
            dst[row + x as usize] = (a << 24) | (rp << 16) | (gp << 8) | bp;
        }
    }
}

/// Captures the non-layered backdrop behind `(screen_x, screen_y, w, h)` and renders a curved-corner lens into `bits`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_screen_glass(
    bits: *mut u32,
    w: i32,
    h: i32,
    screen_x: i32,
    screen_y: i32,
    radius: f32,
    square_top: bool,
    style: &LensStyle,
) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let margin = (style.refract_px.ceil() as i32 + style.blur_radius).clamp(6, 28);
    let (bw, bh) = (w + margin * 2, h + margin * 2);
    let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
    let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let scr = GetDC(null_mut());
    if scr.is_null() { return false; }
    let dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut cap_bits = null_mut();
    let bmp = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut cap_bits, null_mut(), 0);
    let ok = if !dc.is_null() && !bmp.is_null() && !cap_bits.is_null() {
        let old = SelectObject(dc, bmp);
        let sx = (screen_x - margin).clamp(vx, (vx + vw - bw).max(vx));
        let sy = (screen_y - margin).clamp(vy, (vy + vh - bh).max(vy));
        // SRCCOPY without CAPTUREBLT reads the real desktop/windows underneath without layered-window flicker or self-capture.
        BitBlt(dc, 0, 0, bw, bh, scr, sx, sy, SRCCOPY);
        GdiFlush();
        let backdrop = std::slice::from_raw_parts(cap_bits as *const u32, (bw * bh) as usize);
        let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        render_lens(dst, w, h, backdrop, bw, bh, margin, radius, square_top, style);
        SelectObject(dc, old);
        true
    } else {
        false
    };
    if !bmp.is_null() { DeleteObject(bmp); }
    if !dc.is_null() { DeleteDC(dc); }
    ReleaseDC(null_mut(), scr);
    ok
}
