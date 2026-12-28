//! Wallpaper-backed backdrop & rendered optical glass cache for Luna (`Dock`, `Capsule`, `Island`).
//! Never calls `WDA_EXCLUDEFROMCAPTURE` or `DwmFlush()` in a loop.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{cell::RefCell, mem::size_of, path::PathBuf, ptr::{null, null_mut}, time::{Duration, Instant, SystemTime}};
use winrust_common::{luna::glass_lens::{self, LensStyle}, wallpaper::{self, Fit}};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
        GetWindowRect, IMAGE_BITMAP, IsWindowVisible, IsZoomed, LR_LOADFROMFILE, LoadImageW,
        SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    },
};

const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const LIVE_TTL: Duration = Duration::from_millis(2800);
const STAMP_INTERVAL: Duration = Duration::from_millis(3000);

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> i32;
}

#[derive(Clone, Copy)]
pub(crate) enum Slot { Dock = 0, Capsule = 1, Island = 2 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GlassKey {
    pub(crate) slot: u8,
    pub(crate) screen_x: i32, pub(crate) screen_y: i32,
    pub(crate) w: i32, pub(crate) h: i32, pub(crate) body_h: i32,
    pub(crate) radius_bits: u32,
    pub(crate) square_top: bool,
    pub(crate) open_bottom: bool,
    pub(crate) backdrop_gen: u64,
    pub(crate) style_key: u64,
}

struct DesktopBackdrop {
    bg_gen: u64, vx: i32, vy: i32, vw: i32, vh: i32,
    live: bool, live_checked_at: Instant, at: Instant,
    stamp: Option<(u64, SystemTime)>,
    px: Vec<u32>,
}

struct RenderedGlass { key: GlassKey, px: Vec<u32>, mask: Vec<u8> }

struct CacheState {
    dirty: bool, next_gen: u64, tried_convert: bool,
    desktop: Option<DesktopBackdrop>,
    slots: [Option<RenderedGlass>; 3],
}

impl CacheState {
    const fn new() -> Self { Self { dirty: true, next_gen: 1, tried_convert: false, desktop: None, slots: [None, None, None] } }
}

thread_local! {
    static STATE: RefCell<CacheState> = const { RefCell::new(CacheState::new()) };
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Stable hash key for a `LensStyle`.
pub(crate) fn style_key(s: &LensStyle) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    let mut mix = |v: u64| { h ^= v; h = h.wrapping_mul(0x0100_0000_01B3); };
    for v in [s.tint_rgb as u64, s.tint_alpha as u64, s.blur_radius as u32 as u64, s.bezel_px.to_bits() as u64, s.refract_px.to_bits() as u64, s.dispersion.to_bits() as u64, s.rim_strength.to_bits() as u64] {
        mix(v);
    }
    h
}

/// Marks cached desktop backdrop and all rendered glass bitmaps dirty (display/DPI/wallpaper/profile change).
pub(crate) fn invalidate() {
    STATE.with_borrow_mut(|st| { st.dirty = true; st.tried_convert = false; st.slots = [None, None, None]; });
}

fn wallpaper_bmp_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join("rs-shell").join("wallpaper.bmp"))
}

fn file_stamp(p: &PathBuf) -> Option<(u64, SystemTime)> {
    std::fs::metadata(p).ok().and_then(|m| Some((m.len(), m.modified().ok()?)))
}

unsafe fn find_wallpaper_engine_hwnd() -> Option<HWND> {
    unsafe extern "system" fn cb(hwnd: HWND, out: LPARAM) -> i32 {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
    if n == 7 && &cls[..7] == &wide("WorkerW")[..7] && IsWindowVisible(hwnd) != 0
        && FindWindowExW(hwnd, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null()).is_null()
        && !FindWindowExW(hwnd, null_mut(), null(), null()).is_null()
    { *(out as *mut HWND) = hwnd; return 0; }
        1
    }
    let mut found: HWND = null_mut();
    EnumWindows(Some(cb), &mut found as *mut _ as LPARAM);
    (!found.is_null()).then_some(found)
}

unsafe fn find_live_desktop_hwnd() -> Option<HWND> {
    if let Some(wpe) = find_wallpaper_engine_hwnd() { return Some(wpe); }
    if winrust_common::live_wallpaper::Live::load().active() {
        for cls in ["rs-desktop", "Progman"] {
            let hw = FindWindowW(wide(cls).as_ptr(), null());
            if !hw.is_null() { return Some(hw); }
        }
    }
    None
}

unsafe fn foreground_covers_primary(vx: i32, vy: i32, vw: i32, vh: i32) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 { return false; }
    if IsZoomed(fg) != 0 { return true; }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(fg, &mut r) != 0 && r.left <= vx + 2 && r.top <= vy + 2 && r.right >= vx + vw - 2 && r.bottom >= vy + vh - 2
}

unsafe fn with_dib<R>(w: i32, h: i32, f: impl FnOnce(HDC, *mut u32) -> Option<R>) -> Option<R> {
    let scr = GetDC(null_mut());
    if scr.is_null() { return None; }
    let dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let out = if !dc.is_null() && !bmp.is_null() && !bits.is_null() {
        let old = SelectObject(dc, bmp);
        let r = f(dc, bits as *mut u32);
        SelectObject(dc, old);
        r
    } else { None };
    if !bmp.is_null() { DeleteObject(bmp); }
    if !dc.is_null() { DeleteDC(dc); }
    ReleaseDC(null_mut(), scr);
    out
}

unsafe fn capture_live(hwnd: HWND, vw: i32, vh: i32) -> Option<Vec<u32>> {
    with_dib(vw, vh, |dc, bits| {
        if PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT) == 0 { return None; }
        GdiFlush();
        let sl = std::slice::from_raw_parts(bits, (vw * vh) as usize);
        let step = (sl.len() / 64).max(1);
        let first = sl[0] & 0x00FF_FFFF;
        sl.iter().step_by(step).any(|&p| (p & 0x00FF_FFFF) != first).then(|| sl.to_vec())
    })
}

unsafe fn paint_fit(ddc: HDC, sdc: HDC, bm: &BITMAP, vw: i32, vh: i32, fit: Fit) {
    let (sw, sh) = (bm.bmWidth.max(1), bm.bmHeight.max(1));
    match fit {
        Fit::Stretch => { StretchBlt(ddc, 0, 0, vw, vh, sdc, 0, 0, sw, sh, SRCCOPY); }
        Fit::Center => { BitBlt(ddc, (vw - sw) / 2, (vh - sh) / 2, sw, sh, sdc, 0, 0, SRCCOPY); }
        Fit::Tile => {
            for y in (0..vh).step_by(sh as usize) {
                for x in (0..vw).step_by(sw as usize) { BitBlt(ddc, x, y, sw.min(vw - x), sh.min(vh - y), sdc, 0, 0, SRCCOPY); }
            }
        }
        Fit::Fit => {
            let s = (vw as f64 / sw as f64).min(vh as f64 / sh as f64);
            let (dw, dh) = ((sw as f64 * s).round() as i32, (sh as f64 * s).round() as i32);
            StretchBlt(ddc, (vw - dw) / 2, (vh - dh) / 2, dw, dh, sdc, 0, 0, sw, sh, SRCCOPY);
        }
        Fit::Fill | Fit::Span => {
            let s = (vw as f64 / sw as f64).max(vh as f64 / sh as f64);
            let (cw, ch) = (((vw as f64 / s).round() as i32).clamp(1, sw), ((vh as f64 / s).round() as i32).clamp(1, sh));
            StretchBlt(ddc, 0, 0, vw, vh, sdc, (sw - cw) / 2, (sh - ch) / 2, cw, ch, SRCCOPY);
        }
    }
}

unsafe fn load_static_wallpaper(path: &PathBuf, vw: i32, vh: i32) -> Option<Vec<u32>> {
    let hbm = LoadImageW(null_mut(), wide(&path.to_string_lossy()).as_ptr(), IMAGE_BITMAP, 0, 0, LR_LOADFROMFILE);
    if hbm.is_null() { return None; }
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(hbm, size_of::<BITMAP>() as i32, (&mut bm as *mut BITMAP).cast()) == 0 { DeleteObject(hbm); return None; }
    let out = with_dib(vw, vh, |ddc, bits| {
        let sdc = CreateCompatibleDC(ddc);
        if sdc.is_null() { return None; }
        let os = SelectObject(sdc, hbm);
        FillRect(ddc, &RECT { left: 0, top: 0, right: vw, bottom: vh }, GetSysColorBrush(COLOR_DESKTOP));
        SetStretchBltMode(ddc, HALFTONE);
        SetBrushOrgEx(ddc, 0, 0, null_mut());
        paint_fit(ddc, sdc, &bm, vw, vh, wallpaper::fit());
        GdiFlush();
        let px = std::slice::from_raw_parts(bits, (vw * vh) as usize).to_vec();
        SelectObject(sdc, os);
        DeleteDC(sdc);
        Some(px)
    });
    DeleteObject(hbm);
    out
}

unsafe fn ensure_desktop(st: &mut CacheState) -> bool {
    let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
    let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1));
    let now = Instant::now();
    let need = match st.desktop.as_ref() {
        None => true,
        Some(d) => st.dirty || d.vx != vx || d.vy != vy || d.vw != vw || d.vh != vh
            || (d.live && now.duration_since(d.at) >= LIVE_TTL && !foreground_covers_primary(vx, vy, vw, vh))
            || (!d.live && now.duration_since(d.live_checked_at) >= STAMP_INTERVAL),
    };
    if need {
        let path = wallpaper_bmp_path();
        let cur_stamp = path.as_ref().and_then(file_stamp);
        let unchanged = !st.dirty && st.desktop.as_ref().is_some_and(|d| !d.live && d.vx == vx && d.vy == vy && d.vw == vw && d.vh == vh && d.stamp == cur_stamp);
        let live_hw = if unchanged && now.duration_since(st.desktop.as_ref().unwrap().live_checked_at) < STAMP_INTERVAL { None } else { find_live_desktop_hwnd() };
        if unchanged && live_hw.is_none() {
            if let Some(d) = st.desktop.as_mut() { d.live_checked_at = now; }
        } else {
            let live_px = live_hw.filter(|_| !foreground_covers_primary(vx, vy, vw, vh)).and_then(|hw| capture_live(hw, vw, vh));
            let (px, is_live, stamp) = if let Some(lp) = live_px {
                (lp, true, cur_stamp)
            } else {
                let spath = path.filter(|p| p.is_file()).or_else(|| if !st.tried_convert { st.tried_convert = true; wallpaper::bmp(false) } else { None });
                let st_stamp = spath.as_ref().and_then(file_stamp);
                if let Some(sp) = spath.and_then(|p| load_static_wallpaper(&p, vw, vh)) { (sp, false, st_stamp) }
                else {
                    let c = GetSysColor(COLOR_DESKTOP);
                    (vec![0xFF00_0000 | ((c & 255) << 16) | (c & 0xFF00) | ((c >> 16) & 255); (vw * vh) as usize], false, None)
                }
            };
        let bg_gen = st.next_gen;
        st.next_gen += 1;
        st.dirty = false;
        st.slots = [None, None, None];
        st.desktop = Some(DesktopBackdrop { bg_gen, vx, vy, vw, vh, live: is_live, live_checked_at: now, at: now, stamp, px });
        }
    }
    st.desktop.is_some()
}

fn crop_desktop(d: &DesktopBackdrop, cx: i32, cy: i32, cw: i32, ch: i32) -> Vec<u32> {
    let mut out = vec![0xFF00_0000u32; (cw * ch) as usize];
    for y in 0..ch {
        let sy = (cy + y - d.vy).clamp(0, d.vh - 1) as usize;
        let sx0 = (cx - d.vx).clamp(0, d.vw - 1) as usize;
        let sx1 = (cx + cw - d.vx).clamp(0, d.vw) as usize;
        let row = &mut out[(y * cw) as usize..((y + 1) * cw) as usize];
        if sx1 > sx0 && sx1 - sx0 == cw as usize { row.copy_from_slice(&d.px[sy * d.vw as usize + sx0..sy * d.vw as usize + sx1]); }
        else { for (x, p) in row.iter_mut().enumerate() { *p = d.px[sy * d.vw as usize + (cx + x as i32 - d.vx).clamp(0, d.vw - 1) as usize]; } }
    }
    out
}

/// Renders optical glass for `slot`, copying cached pixels (`copy_from_slice`) when unchanged (<0.05 ms, zero blur/SDF).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn render_cached(
    slot: Slot, dst: &mut [u32], screen_x: i32, screen_y: i32, w: i32, h: i32,
    body_h: i32, radius: f32, square_top: bool, open_bottom: bool, style: &LensStyle, build_mask: bool,
) -> bool {
    let (total, body_px) = ((w * h) as usize, (w * body_h.min(h)) as usize);
    if w <= 0 || h <= 0 || body_h <= 0 || dst.len() < total { return false; }
    let sk = style_key(style);
    STATE.with_borrow_mut(|st| {
        if !ensure_desktop(st) { return false; }
        let Some(desk) = st.desktop.as_ref() else { return false };
        let key = GlassKey { slot: slot as u8, screen_x, screen_y, w, h, body_h: body_h.min(h), radius_bits: radius.to_bits(), square_top, open_bottom, backdrop_gen: desk.bg_gen, style_key: sk };
        let idx = slot as usize;
        if st.slots[idx].as_ref().is_none_or(|e| e.key != key || e.px.len() != total || (build_mask && e.mask.len() != total)) {
            let margin = (style.refract_px.ceil() as i32 + style.blur_radius).clamp(6, 28);
            let (cx, cy, cw, ch, _, _) = glass_lens::capture_bounds(screen_x, screen_y, w, key.body_h, margin, [desk.vx, desk.vy, desk.vw, desk.vh]);
            let bg = crop_desktop(desk, cx, cy, cw, ch);
            let mut px = vec![0u32; total];
            glass_lens::render_lens_at_edges(&mut px[..body_px], w, key.body_h, &bg, cw, ch, (screen_x - cx) as f32, (screen_y - cy) as f32, radius, square_top, open_bottom, style);
            let mask = if build_mask { px.iter().map(|&p| (p >> 24) as u8).collect() } else { Vec::new() };
            if matches!(slot, Slot::Island) {
                for p in &mut px[..body_px] {
                    let a = (*p >> 24) & 255;
                    *p = if a == 255 { *p } else if a == 0 { 0xFF00_0000 | (style.tint_rgb & 0x00FF_FFFF) } else {
                        let un = |sh: u32| ((((*p >> sh) & 255) * 255 + a / 2) / a).min(255);
                        0xFF00_0000 | (un(16) << 16) | (un(8) << 8) | un(0)
                    };
                }
                if body_px < total { px[body_px..total].fill(0); }
            }
            st.slots[idx] = Some(RenderedGlass { key, px, mask });
        }
        st.slots[idx].as_ref().is_some_and(|e| { dst[..total].copy_from_slice(&e.px); true })
    })
}

/// Borrows the cached Dock per-pixel alpha mask without allocating.
pub(crate) fn with_dock_mask<R>(w: i32, h: i32, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let want = (w * h) as usize;
    STATE.with_borrow(|st| st.slots[Slot::Dock as usize].as_ref().filter(|e| e.mask.len() == want).map(|e| f(&e.mask)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn style_key_and_glass_key_distinguish_params() {
        let (a, b) = (style_key(&LensStyle::capsule()), style_key(&LensStyle::island()));
        assert_ne!(a, b);
        assert_eq!(a, style_key(&LensStyle::capsule()));
        let k1 = GlassKey { slot: 0, screen_x: 0, screen_y: 0, w: 100, h: 40, body_h: 40, radius_bits: 18f32.to_bits(), square_top: false, open_bottom: false, backdrop_gen: 1, style_key: a };
        assert_ne!(k1, GlassKey { backdrop_gen: 2, ..k1 });
        assert_ne!(k1, GlassKey { open_bottom: true, ..k1 });
    }
}
