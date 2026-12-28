//! True desktop wallpaper backdrop sampling for Luna desktop widgets (static `WALL`, live `PrintWindow`, or screen fallback).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, mem::size_of, ptr::null_mut, time::{Duration, Instant}};
use winrust_common::luna::glass_lens::{self, LensStyle};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*};

const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const LIVE_CACHE_TTL: Duration = Duration::from_millis(400);

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> i32;
}

struct LiveSnap {
    vx: i32,
    vy: i32,
    w: i32,
    h: i32,
    at: Instant,
    px: Vec<u32>,
}

thread_local! {
    static LIVE_SNAP: RefCell<Option<LiveSnap>> = const { RefCell::new(None) };
}

unsafe fn sample_static_wall(bmp: isize, wall_w: i32, wall_h: i32, rx: i32, ry: i32, bw: i32, bh: i32) -> Option<Vec<u32>> {
    if bmp == 0 || wall_w <= 0 || wall_h <= 0 || bw <= 0 || bh <= 0 { return None; }
    let scr = GetDC(null_mut());
    if scr.is_null() { return None; }
    let dst_dc = CreateCompatibleDC(scr);
    let src_dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut cap_bits = null_mut();
    let dib = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut cap_bits, null_mut(), 0);
    let out = if !dst_dc.is_null() && !src_dc.is_null() && !dib.is_null() && !cap_bits.is_null() {
        let old_d = SelectObject(dst_dc, dib);
        let old_s = SelectObject(src_dc, bmp as HGDIOBJ);
        let px_slice = std::slice::from_raw_parts_mut(cap_bits as *mut u32, (bw * bh) as usize);
        px_slice.fill(0xFF00_0000);
        let (dx0, sx0) = if rx < 0 { (-rx, 0) } else { (0, rx) };
        let (dy0, sy0) = if ry < 0 { (-ry, 0) } else { (0, ry) };
        let cw = (bw - dx0).min(wall_w - sx0);
        let ch = (bh - dy0).min(wall_h - sy0);
        if cw > 0 && ch > 0 {
            BitBlt(dst_dc, dx0, dy0, cw, ch, src_dc, sx0, sy0, SRCCOPY);
            GdiFlush();
        }
        let v = px_slice.to_vec();
        SelectObject(src_dc, old_s);
        SelectObject(dst_dc, old_d);
        Some(v)
    } else {
        None
    };
    if !dib.is_null() { DeleteObject(dib); }
    if !src_dc.is_null() { DeleteDC(src_dc); }
    if !dst_dc.is_null() { DeleteDC(dst_dc); }
    ReleaseDC(null_mut(), scr);
    out
}

unsafe fn capture_live_desktop(desktop_hwnd: HWND, vx: i32, vy: i32, vw: i32, vh: i32) -> Option<LiveSnap> {
    if desktop_hwnd.is_null() || vw <= 0 || vh <= 0 { return None; }
    let scr = GetDC(null_mut());
    if scr.is_null() { return None; }
    let dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: vw, biHeight: -vh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut cap_bits = null_mut();
    let dib = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut cap_bits, null_mut(), 0);
    let out = if !dc.is_null() && !dib.is_null() && !cap_bits.is_null() {
        let old = SelectObject(dc, dib);
        let ok = PrintWindow(desktop_hwnd, dc, PW_RENDERFULLCONTENT) != 0;
        GdiFlush();
        let res = if ok {
            let slice = std::slice::from_raw_parts(cap_bits as *const u32, (vw * vh) as usize);
            let step = (slice.len() / 64).max(1);
            let non_black = slice.iter().step_by(step).any(|&p| p & 0x00FF_FFFF != 0);
            non_black.then(|| LiveSnap { vx, vy, w: vw, h: vh, at: Instant::now(), px: slice.to_vec() })
        } else {
            None
        };
        SelectObject(dc, old);
        res
    } else {
        None
    };
    if !dib.is_null() { DeleteObject(dib); }
    if !dc.is_null() { DeleteDC(dc); }
    ReleaseDC(null_mut(), scr);
    out
}

unsafe fn sample_live_crop(desktop_hwnd: HWND, vx: i32, vy: i32, vw: i32, vh: i32, sx: i32, sy: i32, bw: i32, bh: i32) -> Option<Vec<u32>> {
    LIVE_SNAP.with_borrow_mut(|slot| {
        let fresh = slot.as_ref().is_some_and(|s| s.vx == vx && s.vy == vy && s.w == vw && s.h == vh && s.at.elapsed() < LIVE_CACHE_TTL);
        if !fresh {
            *slot = capture_live_desktop(desktop_hwnd, vx, vy, vw, vh);
        }
        let s = slot.as_ref()?;
        let mut out = vec![0xFF00_0000u32; (bw * bh) as usize];
        for y in 0..bh {
            let src_y = (sy + y - s.vy).clamp(0, s.h - 1) as usize;
            let row = &mut out[(y * bw) as usize..((y + 1) * bw) as usize];
            for (x, dst) in row.iter_mut().enumerate() {
                let src_x = (sx + x as i32 - s.vx).clamp(0, s.w - 1) as usize;
                *dst = s.px[src_y * s.w as usize + src_x];
            }
        }
        Some(out)
    })
}

/// Renders curved-corner Liquid Glass over the real desktop wallpaper behind `(screen_x, screen_y, w, h)`.
pub(crate) unsafe fn paint_widget_glass(bits: *mut u32, w: i32, h: i32, screen_x: i32, screen_y: i32, radius: f32, style: &LensStyle) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let (desktop_hwnd, widget_hwnds) = super::host::HOST.with_borrow(|st| {
        (st.desktop_hwnd, st.wins.values().map(|win| win.hwnd).collect::<Vec<_>>())
    });
    let (vx, vy, vw, vh) = crate::virt();
    let margin = (style.refract_px.ceil() as i32 + style.blur_radius).clamp(6, 28);
    let (sx, sy, bw, bh, ox, oy) = glass_lens::capture_bounds(screen_x, screen_y, w, h, margin, [vx, vy, vw, vh]);

    let backdrop = if !crate::desk_alpha::is_live() {
        let (bmp, wall_w, wall_h) = crate::WALL.get();
        sample_static_wall(bmp, wall_w, wall_h, sx - vx, sy - vy, bw, bh)
    } else {
        sample_live_crop(desktop_hwnd, vx, vy, vw, vh, sx, sy, bw, bh)
    };
    if let Some(bg) = backdrop {
        let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        glass_lens::render_lens_at(dst, w, h, &bg, bw, bh, ox as f32, oy as f32, radius, false, style);
        return true;
    }
    glass_lens::paint_screen_glass_behind(&widget_hwnds, bits, w, h, screen_x, screen_y, radius, false, style)
}
