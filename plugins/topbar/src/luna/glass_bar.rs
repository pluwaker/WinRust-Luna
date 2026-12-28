//! Optical curved-corner Liquid Glass background pass for Luna's floating bottom dock, top-right capsule, and Dynamic Island.

use super::*;
use super::glass_cache::{self, Slot};
use winrust_common::luna::glass_lens::LensStyle;

/// Whether Luna's pure-Rust optical glass lens should render on the horizontal taskbar (even at 100% opacity).
pub(crate) fn dock_glass_active() -> bool {
    crate::luna::active() && !crate::vert() && !crate::style().glass()
}

/// Drops cached screen backdrops and rendered glass bitmaps for Dock, Capsule, and Dynamic Island.
pub(crate) fn invalidate_glass_cache() {
    glass_cache::invalidate();
}

/// Renders (or copies from cache) the refracting curved-corner glass lens for Luna's dock into `bits`.
pub(crate) unsafe fn paint_dock_glass(hwnd: HWND, bits: *mut u32, w: i32, h: i32, alpha: u8) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let mut wr: RECT = zeroed();
    GetWindowRect(hwnd, &mut wr);
    let rad = sc(18).min(h / 2) as f32;
    let tint = {
        let c = pal().bg;
        ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
    };
    let style = LensStyle::dock(tint, alpha);
    let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    glass_cache::render_cached(Slot::Dock, dst, wr.left, wr.top, w, h, h, rad, false, &style, false, true)
}

/// Applies the cached rounded glass lens alpha mask to `bits` (keeping crisp icons/text inside) and presents via `UpdateLayeredWindow`.
pub(crate) unsafe fn present_dock_glass(hwnd: HWND, wdc: HDC, dc: HDC, bits: *mut u32, w: i32, h: i32) {
    if !bits.is_null() {
        let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        glass_cache::with_dock_mask(w, h, |mask| {
            for (p, &m) in px.iter_mut().zip(mask.iter()) {
                let a = m as u32;
                if a == 0 { *p = 0; }
                else if a < 255 {
                    let r = ((*p >> 16) & 255) * a / 255;
                    let g = ((*p >> 8) & 255) * a / 255;
                    let b = (*p & 255) * a / 255;
                    *p = (a << 24) | (r << 16) | (g << 8) | b;
                } else {
                    *p |= 0xFF00_0000;
                }
            }
        });
    }
    let mut wr: RECT = zeroed();
    GetWindowRect(hwnd, &mut wr);
    let (dst, size, src) = (POINT { x: wr.left, y: wr.top }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    if UpdateLayeredWindow(hwnd, wdc, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA) == 0 && GetLastError() == ERROR_INVALID_PARAMETER {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
        UpdateLayeredWindow(hwnd, wdc, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    }
}

/// Renders (or copies from cache) optical glass behind Luna's top-right status capsule.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_capsule_glass(_hwnd: HWND, bits: *mut u32, w: i32, h: i32, screen_x: i32, screen_y: i32, radius: f32, square_top: bool) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let style = LensStyle::capsule();
    let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    glass_cache::render_cached(Slot::Capsule, dst, screen_x, screen_y, w, h, h, radius, square_top, &style, false, false)
}

/// Renders (or copies from cache) optical glass behind Dynamic Island (`body_h` excludes droplet room below the wavy edge).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_island_glass(_hwnd: HWND, px: &mut [u32], w: i32, h: i32, screen_x: i32, screen_y: i32, body_h: i32, radius_px: f32, square_top: bool) -> bool {
    if w <= 0 || h <= 0 || body_h <= 2 || px.len() < (w * h) as usize { return false; }
    let style = LensStyle::island();
    glass_cache::render_cached(Slot::Island, px, screen_x, screen_y, w, h, body_h.min(h), radius_px, square_top, &style, true, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::luna::glass_lens;
    use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromScan0, GdipDisposeImage, GdipSaveImageToFile, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpImage};
    use windows_sys::core::GUID;

    const PNG_CLSID: GUID = GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
    const PIXEL_FMT_32BPP_PARGB: i32 = 0x000E_200B;

    #[test]
    fn render_glass_lens_refraction_snapshot() {
        let (cw, ch, m) = (440i32, 220i32, 28i32);
        let (gw, gh) = (320i32, 120i32);
        let (gx, gy) = ((cw - gw) / 2, (ch - gh) / 2);
        let mut canvas = vec![0xFF00_0000u32; (cw * ch) as usize];
        for y in 0..ch {
            let yf = y as f32 / ch as f32;
            for x in 0..cw {
                let xf = x as f32 / cw as f32;
                let glow1 = ((-(xf - 0.24).powi(2) - (yf - 0.28).powi(2)) / 0.14).exp();
                let glow2 = ((-(xf - 0.78).powi(2) - (yf - 0.72).powi(2)) / 0.18).exp();
                let diag = ((x + y) % 52 < 3) as i32 as f32 * 0.22;
                let grid = ((x % 26 < 1) || (y % 26 < 1)) as i32 as f32 * 0.16;
                let r = (22.0 + glow1 * 95.0 + glow2 * 52.0 + (diag + grid) * 200.0).clamp(0.0, 255.0) as u32;
                let g = (26.0 + glow1 * 118.0 + glow2 * 76.0 + (diag + grid) * 210.0).clamp(0.0, 255.0) as u32;
                let b = (38.0 + glow1 * 155.0 + glow2 * 130.0 + (diag + grid) * 225.0).clamp(0.0, 255.0) as u32;
                canvas[(y * cw + x) as usize] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
        let (bw, bh) = (gw + m * 2, gh + m * 2);
        let mut backdrop = vec![0u32; (bw * bh) as usize];
        for y in 0..bh {
            for x in 0..bw {
                let sx = (gx - m + x).clamp(0, cw - 1);
                let sy = (gy - m + y).clamp(0, ch - 1);
                backdrop[(y * bw + x) as usize] = canvas[(sy * cw + sx) as usize];
            }
        }
        let mut lens = vec![0u32; (gw * gh) as usize];
        glass_lens::render_lens(&mut lens, gw, gh, &backdrop, bw, bh, m, (gh / 2) as f32, false, &LensStyle::widget_glass());
        for y in 0..gh {
            for x in 0..gw {
                let src = lens[(y * gw + x) as usize];
                let a = (src >> 24) & 255;
                if a == 0 { continue; }
                let di = ((gy + y) * cw + (gx + x)) as usize;
                let dst = canvas[di];
                let inv = 255 - a;
                let r = (((src >> 16) & 255) + (((dst >> 16) & 255) * inv / 255)).min(255);
                let g = (((src >> 8) & 255) + (((dst >> 8) & 255) * inv / 255)).min(255);
                let b = ((src & 255) + ((dst & 255) * inv / 255)).min(255);
                canvas[di] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
        let out = std::path::Path::new(r"d:\WinLoveOnRust\verification-shots\m6\glass-lens-refraction.png");
        if let Some(p) = out.parent() { let _ = std::fs::create_dir_all(p); }
        unsafe {
            let mut tok = 0usize;
            let inp = GdiplusStartupInput { GdiplusVersion: 1, ..zeroed() };
            GdiplusStartup(&mut tok, &inp, null_mut());
            let mut img: *mut GpBitmap = null_mut();
            assert_eq!(GdipCreateBitmapFromScan0(cw, ch, cw * 4, PIXEL_FMT_32BPP_PARGB, canvas.as_mut_ptr().cast(), &mut img), 0);
            let wpath = wide(&out.to_string_lossy());
            assert_eq!(GdipSaveImageToFile(img as *mut GpImage, wpath.as_ptr(), &PNG_CLSID, null()), 0);
            GdipDisposeImage(img as *mut GpImage);
        }
    }
}
