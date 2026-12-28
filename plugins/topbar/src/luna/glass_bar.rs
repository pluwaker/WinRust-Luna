//! Optical curved-corner Liquid Glass background pass for Luna's floating bottom dock.

use super::*;
use winrust_common::luna::glass_lens::{self, LensStyle};

/// Captures behind `hwnd` and renders a refracting curved-corner glass lens into `bits`,
/// returning the per-pixel corner coverage alpha mask for `present_dock_glass`.
pub(crate) unsafe fn paint_dock_glass(hwnd: HWND, bits: *mut u32, w: i32, h: i32, alpha: u8) -> Option<Vec<u8>> {
    if bits.is_null() || w <= 0 || h <= 0 { return None; }
    let mut wr: RECT = zeroed();
    GetWindowRect(hwnd, &mut wr);
    let rad = sc(18).min(h / 2) as f32;
    let tint = {
        let c = pal().bg;
        ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
    };
    let style = LensStyle::dock(tint, alpha);
    if !glass_lens::paint_screen_glass(bits, w, h, wr.left, wr.top, rad, false, &style) {
        return None;
    }
    let slice = std::slice::from_raw_parts(bits, (w * h) as usize);
    Some(slice.iter().map(|&p| (p >> 24) as u8).collect())
}

/// Applies the rounded glass lens alpha mask to `bits` (keeping crisp icons/text inside) and presents via `UpdateLayeredWindow`.
pub(crate) unsafe fn present_dock_glass(hwnd: HWND, wdc: HDC, dc: HDC, bits: *mut u32, w: i32, h: i32, mask: &[u8]) {
    if !bits.is_null() && mask.len() == (w * h) as usize {
        let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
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
    }
    let mut wr: RECT = zeroed();
    GetWindowRect(hwnd, &mut wr);
    let (dst, size, src) = (POINT { x: wr.left, y: wr.top }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, wdc, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromScan0, GdipDisposeImage, GdipSaveImageToFile, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpImage};
    use windows_sys::core::GUID;

    const PNG_CLSID: GUID = GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
    const PIXEL_FMT_32BPP_PARGB: i32 = 0x000E_200B;

    #[test]
    fn render_glass_lens_refraction_snapshot() {
        let (cw, ch, m) = (360i32, 220i32, 28i32);
        let (gw, gh) = (260i32, 140i32);
        let (gx, gy) = ((cw - gw) / 2, (ch - gh) / 2);
        let mut canvas = vec![0xFF00_0000u32; (cw * ch) as usize];
        for y in 0..ch {
            for x in 0..cw {
                let grid = (x % 20 < 2) || (y % 20 < 2);
                let diag = ((x + y) / 48) % 2 == 0;
                let base = if grid {
                    0xFFE8EEFF
                } else if diag {
                    let r = (38 + x * 170 / cw) as u32;
                    let g = (48 + y * 130 / ch) as u32;
                    let b = (110 + (cw - x) * 120 / cw) as u32;
                    0xFF00_0000 | (r << 16) | (g << 8) | b
                } else {
                    let r = (24 + y * 100 / ch) as u32;
                    let g = (28 + x * 90 / cw) as u32;
                    let b = (56 + y * 140 / ch) as u32;
                    0xFF00_0000 | (r << 16) | (g << 8) | b
                };
                canvas[(y * cw + x) as usize] = base;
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
        glass_lens::render_lens(&mut lens, gw, gh, &backdrop, bw, bh, m, 36.0, false, &LensStyle::widget_glass());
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
