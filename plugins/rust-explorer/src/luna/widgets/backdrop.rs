//! True desktop wallpaper backdrop sampling and per-widget rendered glass cache for Luna desktop widgets.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, mem::size_of, ptr::null_mut, time::{Duration, Instant}};
use winrust_common::luna::glass_lens::{self, LensStyle};
use windows_sys::Win32::{
    Foundation::{HWND, RECT}, Graphics::Gdi::*,
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed},
};

const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const LIVE_CACHE_TTL: Duration = Duration::from_millis(3_000);
const MAX_GLASS_CACHE: usize = 48;
const LIVE_GEN_BIT: u64 = 1u64 << 63;

pub(crate) const STYLE_GLASS: u8 = 0;
pub(crate) const STYLE_OLED: u8 = 1;

#[link(name = "user32")]
unsafe extern "system" { fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> i32; }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlassKey { screen_x: i32, screen_y: i32, w: i32, h: i32, radius_bits: u32, style_kind: u8, backdrop_gen: u64 }

struct GlassEntry { last_used: u64, px: Vec<u32> }

struct GlassCache { tick: u64, entries: HashMap<GlassKey, GlassEntry> }

impl GlassCache {
    fn new() -> Self { Self { tick: 0, entries: HashMap::new() } }
    fn clear(&mut self) { self.entries.clear(); self.tick = 0; }
    fn prune_mode_gen(&mut self, live: bool, keep_gen: u64) {
        self.entries.retain(|k, _| ((k.backdrop_gen & LIVE_GEN_BIT) != 0) != live || k.backdrop_gen == keep_gen);
    }
    fn copy_or_render(&mut self, key: GlassKey, dst: &mut [u32], render: impl FnOnce(&mut [u32]) -> bool) -> bool {
        let len = (key.w as usize).saturating_mul(key.h as usize);
        if dst.len() < len || len == 0 { return false; }
        self.tick = self.tick.wrapping_add(1);
        let now_tick = self.tick;
        if let Some(entry) = self.entries.get_mut(&key) {
            if entry.px.len() == len {
                entry.last_used = now_tick;
                dst[..len].copy_from_slice(&entry.px);
                return true;
            }
        }
        let mut rendered = vec![0u32; len];
        if !render(&mut rendered) { return false; }
        self.prune_mode_gen((key.backdrop_gen & LIVE_GEN_BIT) != 0, key.backdrop_gen);
        if self.entries.len() >= MAX_GLASS_CACHE && !self.entries.contains_key(&key) {
            if let Some(oldest) = self.entries.iter().min_by_key(|(_, v)| v.last_used).map(|(k, _)| *k) {
                self.entries.remove(&oldest);
            }
        }
        dst[..len].copy_from_slice(&rendered);
        self.entries.insert(key, GlassEntry { last_used: now_tick, px: rendered });
        true
    }
}

struct LiveSnap { vx: i32, vy: i32, w: i32, h: i32, backdrop_gen: u64, at: Instant, px: Vec<u32> }

thread_local! {
    static LIVE_SNAP: RefCell<Option<LiveSnap>> = const { RefCell::new(None) };
    static LIVE_GEN_SEQ: RefCell<u64> = const { RefCell::new(0) };
    static GLASS_CACHE: RefCell<GlassCache> = RefCell::new(GlassCache::new());
}

#[inline]
fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn static_backdrop_gen(bmp: isize, wall_w: i32, wall_h: i32, vx: i32, vy: i32) -> u64 {
    let mut h = mix64(bmp as u64 ^ 0x517C_C1B7_2722_0A95);
    h = mix64(h ^ (((wall_w as u32 as u64) << 32) | wall_h as u32 as u64));
    mix64(h ^ (((vx as u32 as u64) << 32) | vy as u32 as u64)) & !LIVE_GEN_BIT
}

fn next_live_gen() -> u64 {
    LIVE_GEN_SEQ.with_borrow_mut(|seq| { *seq = seq.wrapping_add(1).max(1); LIVE_GEN_BIT | (*seq & !LIVE_GEN_BIT) })
}

pub(crate) fn clear_glass_cache() { GLASS_CACHE.with_borrow_mut(GlassCache::clear); }

unsafe fn desktop_covered(mon: [i32; 4], hidden_for_fs: bool) -> bool {
    if hidden_for_fs || super::host_wnd::foreground_covers(mon) { return true; }
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 || IsZoomed(fg) == 0 { return false; }
    let mut r = RECT::default();
    GetWindowRect(fg, &mut r) != 0 && r.left < mon[2] && r.right > mon[0] && r.top < mon[3] && r.bottom > mon[1]
}

unsafe fn make_dib(scr: HDC, w: i32, h: i32) -> (HDC, HBITMAP, *mut u32) {
    let dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits = null_mut();
    let dib = CreateDIBSection(scr, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (dc, dib, bits.cast::<u32>())
}

unsafe fn sample_static_wall(bmp: isize, wall_w: i32, wall_h: i32, rx: i32, ry: i32, bw: i32, bh: i32) -> Option<Vec<u32>> {
    if bmp == 0 || wall_w <= 0 || wall_h <= 0 || bw <= 0 || bh <= 0 { return None; }
    let scr = GetDC(null_mut());
    if scr.is_null() { return None; }
    let (dst_dc, dib, bits) = make_dib(scr, bw, bh);
    let src_dc = CreateCompatibleDC(scr);
    let out = if !dst_dc.is_null() && !src_dc.is_null() && !dib.is_null() && !bits.is_null() {
        let (old_d, old_s) = (SelectObject(dst_dc, dib), SelectObject(src_dc, bmp as HGDIOBJ));
        let px = std::slice::from_raw_parts_mut(bits, (bw * bh) as usize);
        px.fill(0xFF00_0000);
        let (dx0, sx0) = if rx < 0 { (-rx, 0) } else { (0, rx) };
        let (dy0, sy0) = if ry < 0 { (-ry, 0) } else { (0, ry) };
        let (cw, ch) = ((bw - dx0).min(wall_w - sx0), (bh - dy0).min(wall_h - sy0));
        if cw > 0 && ch > 0 { BitBlt(dst_dc, dx0, dy0, cw, ch, src_dc, sx0, sy0, SRCCOPY); GdiFlush(); }
        let v = px.to_vec();
        SelectObject(src_dc, old_s);
        SelectObject(dst_dc, old_d);
        Some(v)
    } else { None };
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
    let (dc, dib, bits) = make_dib(scr, vw, vh);
    let out = if !dc.is_null() && !dib.is_null() && !bits.is_null() {
        let old = SelectObject(dc, dib);
        let ok = PrintWindow(desktop_hwnd, dc, PW_RENDERFULLCONTENT) != 0;
        GdiFlush();
        let res = if ok {
            let slice = std::slice::from_raw_parts(bits, (vw * vh) as usize);
            let step = (slice.len() / 64).max(1);
            slice.iter().step_by(step).any(|&p| p & 0x00FF_FFFF != 0)
                .then(|| LiveSnap { vx, vy, w: vw, h: vh, backdrop_gen: next_live_gen(), at: Instant::now(), px: slice.to_vec() })
        } else { None };
        SelectObject(dc, old);
        res
    } else { None };
    if !dib.is_null() { DeleteObject(dib); }
    if !dc.is_null() { DeleteDC(dc); }
    ReleaseDC(null_mut(), scr);
    out
}

unsafe fn ensure_live_gen(desktop_hwnd: HWND, mon: [i32; 4], hidden_for_fs: bool, vx: i32, vy: i32, vw: i32, vh: i32) -> Option<u64> {
    let covered = desktop_covered(mon, hidden_for_fs);
    LIVE_SNAP.with_borrow_mut(|slot| {
        let fresh = slot.as_ref().is_some_and(|s| s.vx == vx && s.vy == vy && s.w == vw && s.h == vh && s.at.elapsed() < LIVE_CACHE_TTL);
        if !fresh && !covered {
            if let Some(snap) = capture_live_desktop(desktop_hwnd, vx, vy, vw, vh) { *slot = Some(snap); }
        }
        slot.as_ref().filter(|s| s.w > 0 && s.h > 0).map(|s| s.backdrop_gen)
    })
}

fn crop_live_snap(sx: i32, sy: i32, bw: i32, bh: i32) -> Option<Vec<u32>> {
    LIVE_SNAP.with_borrow(|slot| {
        let s = slot.as_ref()?;
        let mut out = vec![0xFF00_0000u32; (bw * bh) as usize];
        for y in 0..bh {
            let src_y = (sy + y - s.vy).clamp(0, s.h - 1) as usize;
            let row = &mut out[(y * bw) as usize..((y + 1) * bw) as usize];
            for (x, dst) in row.iter_mut().enumerate() {
                *dst = s.px[src_y * s.w as usize + (sx + x as i32 - s.vx).clamp(0, s.w - 1) as usize];
            }
        }
        Some(out)
    })
}

/// Renders curved-corner Liquid Glass over the cached desktop wallpaper behind `(screen_x, screen_y, w, h)`.
/// On cache hit, copies pre-rendered glass pixels (`copy_from_slice`) with zero blur/SDF work.
/// Never falls back to `WDA_EXCLUDEFROMCAPTURE` polling.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_widget_glass(bits: *mut u32, w: i32, h: i32, screen_x: i32, screen_y: i32, radius: f32, style_kind: u8, style: &LensStyle) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 { return false; }
    let (desktop_hwnd, mon, hidden_for_fs) = super::host::HOST.with_borrow(|st| (st.desktop_hwnd, st.mon, st.hidden_for_fs));
    let (vx, vy, vw, vh) = crate::virt();
    let (bmp, wall_w, wall_h) = crate::WALL.get();
    let live_gen = if crate::desk_alpha::is_live() { ensure_live_gen(desktop_hwnd, mon, hidden_for_fs, vx, vy, vw, vh) } else { None };
    let (use_live, backdrop_gen) = if let Some(g) = live_gen {
        (true, g)
    } else if bmp != 0 && wall_w > 0 && wall_h > 0 {
        (false, static_backdrop_gen(bmp, wall_w, wall_h, vx, vy))
    } else {
        return false;
    };
    let key = GlassKey { screen_x, screen_y, w, h, radius_bits: radius.to_bits(), style_kind, backdrop_gen };
    let dst = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    GLASS_CACHE.with_borrow_mut(|cache| {
        cache.copy_or_render(key, dst, |out| {
            let margin = (style.refract_px.ceil() as i32 + style.blur_radius).clamp(6, 28);
            let (sx, sy, bw, bh, ox, oy) = glass_lens::capture_bounds(screen_x, screen_y, w, h, margin, [vx, vy, vw, vh]);
            let bg = if use_live { crop_live_snap(sx, sy, bw, bh) } else { sample_static_wall(bmp, wall_w, wall_h, sx - vx, sy - vy, bw, bh) };
            let Some(bg) = bg else { return false; };
            glass_lens::render_lens_at(out, w, h, &bg, bw, bh, ox as f32, oy as f32, radius, false, style);
            true
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_cache_hits_and_keys_on_geometry_style_and_gen() {
        let (mut cache, mut dst, mut renders) = (GlassCache::new(), vec![0u32; 16], 0usize);
        let base = GlassKey { screen_x: 10, screen_y: 20, w: 4, h: 4, radius_bits: 16.0f32.to_bits(), style_kind: STYLE_GLASS, backdrop_gen: 1 };
        assert!(cache.copy_or_render(base, &mut dst, |buf| { renders += 1; buf.fill(0xFF11_2233); true }));
        dst.fill(0);
        assert!(cache.copy_or_render(base, &mut dst, |_| { renders += 1; true }));
        assert_eq!((renders, dst[15]), (1, 0xFF11_2233));
        let alt = [GlassKey { screen_x: 11, ..base }, GlassKey { radius_bits: 20.0f32.to_bits(), ..base }, GlassKey { style_kind: STYLE_OLED, ..base }, GlassKey { backdrop_gen: 2, ..base }];
        for (i, k) in alt.into_iter().enumerate() {
            assert!(cache.copy_or_render(k, &mut dst, |buf| { renders += 1; buf.fill(i as u32 + 1); true }));
        }
        assert_eq!((renders, cache.entries.len()), (5, 1));
    }

    #[test]
    fn backdrop_gen_keys_on_wall_tuple_and_live_ttl_is_throttled() {
        assert!(LIVE_CACHE_TTL >= Duration::from_millis(3_000));
        let g0 = static_backdrop_gen(100, 1920, 1080, 0, 0);
        assert_eq!(g0, static_backdrop_gen(100, 1920, 1080, 0, 0));
        assert_eq!(g0 & LIVE_GEN_BIT, 0);
        for g in [static_backdrop_gen(101, 1920, 1080, 0, 0), static_backdrop_gen(100, 2560, 1080, 0, 0), static_backdrop_gen(100, 1920, 1440, 0, 0), static_backdrop_gen(100, 1920, 1080, -1920, 0), static_backdrop_gen(100, 1920, 1080, 0, 10)] {
            assert_ne!(g0, g);
        }
        assert_ne!(next_live_gen() & LIVE_GEN_BIT, 0);
    }

    #[test]
    fn glass_cache_evicts_lru_at_cap() {
        let (mut cache, mut dst) = (GlassCache::new(), vec![0u32; 1]);
        for i in 0..(MAX_GLASS_CACHE + 5) {
            let k = GlassKey { screen_x: i as i32, screen_y: 0, w: 1, h: 1, radius_bits: 0, style_kind: STYLE_GLASS, backdrop_gen: 7 };
            assert!(cache.copy_or_render(k, &mut dst, |buf| { buf[0] = i as u32; true }));
        }
        assert_eq!(cache.entries.len(), MAX_GLASS_CACHE);
    }
}
