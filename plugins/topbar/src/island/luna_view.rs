//! Luna minimalist Dynamic Island view: compact playing pill and 3-row expanded media player.

use super::*;
use crate::luna::media_pub;
use windows::core::Interface;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, GdipBitmapGetPixel, GdipCreateBitmapFromScan0, GdipDisposeImage,
    GdipDrawImageRectRectI, GdipGetImageGraphicsContext, GdipGetImageHeight, GdipGetImageWidth,
    GdipLoadImageFromStream, GdipResetClip, GdipSetClipPath, GdipSetInterpolationMode, GpBitmap,
    GpImage, InterpolationModeHighQualityBicubic,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SetCursor;
use winrust_common::luna::tokens;

const LUNA_PILL_MAX: f32 = 240.0;
const LUNA_PILL_H: f32 = 40.0;
const LUNA_EXP: (f32, f32) = (304.0, 128.0);
const LUNA_EXP_LYRICS: (f32, f32) = (304.0, 248.0);
const G_LYRICS: &str = "\u{E8FD}";
const COVER_CACHE_PX: i32 = 112;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

thread_local! {
    static COVER_IMG: RefCell<Option<(String, isize, Option<u32>)>> = const { RefCell::new(None) };
}

/// Luna island colors `(bg, line, fg, muted, accent)`, following WinRust's live `pal().accent`.
pub(super) fn colors() -> (u32, u32, u32, u32, u32) {
    (tokens::colorref(tokens::MENU_BG), rgb(46, 48, 56), tokens::colorref(tokens::FG), tokens::colorref(tokens::MUTED), pal().accent)
}

/// Whether the collapsed Luna playing pill should stay visible in the reserved top strip.
pub(super) fn wants_pill(playing: bool, timer: bool) -> bool {
    crate::luna::active() && playing && !timer
}

/// Returns Luna-specific dimensions when active; `None` delegates to legacy Dynamic Island sizing.
pub(super) fn dims(s: Size, wide: bool, has_media: bool) -> Option<(f32, f32)> {
    if !crate::luna::active() { return None; }
    match s {
        Size::Compact if wide => Some((LUNA_PILL_MAX, LUNA_PILL_H)),
        Size::Expanded if has_media => Some(if luna_lyrics::is_open() { LUNA_EXP_LYRICS } else { LUNA_EXP }),
        _ => None,
    }
}

/// Whether a pointer inside `over` should disable click-through on the compact Luna pill.
pub(super) fn pill_hit(over: Option<(i32, i32)>, alert: bool, asking: bool) -> bool {
    crate::luna::active() && !alert && !asking && over.is_some_and(|(_, y)| y >= 0) && media().is_some_and(|m| m.playing)
}

/// Handles `WM_SETCURSOR` for the island window: hand cursor over interactive buttons or clickable Luna pill.
pub(super) unsafe fn set_cursor(h: HWND) -> LRESULT {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    ScreenToClient(h, &mut p);
    let interactive = wnd::button_at(p.x, p.y).is_some() || ST.with_borrow(|s| {
        crate::luna::active() && !s.through && s.hud.is_none() && s.h >= 24.0 && media().is_some_and(|m| m.playing)
    });
    SetCursor(LoadCursorW(null_mut(), if interactive { IDC_HAND } else { IDC_ARROW }));
    1
}

/// Button rects for Luna's 3-row expanded media player (in window px). Anchored to top so lyrics expand downward cleanly.
pub(super) fn buttons(w: i32, _h: i32) -> Vec<(RECT, Btn)> {
    let top_pad = if notch() { sc(NOTCH_EXTRA as i32) } else { 0 };
    let mut v = Vec::with_capacity(7);
    if crate::opt(Opt::IslandNoOpen) == 0 {
        v.push((RECT { left: sc(10), top: top_pad + sc(8), right: w - sc(10), bottom: top_pad + sc(56) }, Btn::Source));
    }
    let seek_top = top_pad + sc(66);
    v.push((RECT { left: sc(52), top: seek_top - sc(8), right: w - sc(52), bottom: seek_top + sc(10) }, Btn::Seek));
    let cy = top_pad + sc(104);
    let sq = |cx: i32, d: i32| RECT { left: cx - d / 2, top: cy - d / 2, right: cx - d / 2 + d, bottom: cy - d / 2 + d };
    let mid = w / 2;
    v.push((sq(sc(26), sc(28)), Btn::Lyrics));
    v.push((sq(mid - sc(46), sc(30)), Btn::Prev));
    v.push((sq(mid, sc(36)), Btn::Play));
    v.push((sq(mid + sc(46), sc(30)), Btn::Next));
    v.push((sq(w - sc(26), sc(28)), Btn::Output));
    v
}

unsafe fn decode_cover_bitmap(bytes: &[u8]) -> Option<(isize, Option<u32>)> {
    if bytes.is_empty() { return None; }
    let stream = SHCreateMemStream(Some(bytes))?;
    let mut src: *mut GpImage = null_mut();
    if GdipLoadImageFromStream(stream.as_raw() as _, &mut src) != 0 || src.is_null() { return None; }
    let (mut sw, mut sh) = (0u32, 0u32);
    GdipGetImageWidth(src, &mut sw);
    GdipGetImageHeight(src, &mut sh);
    let mut dst: *mut GpBitmap = null_mut();
    let ok = sw > 0 && sh > 0 && GdipCreateBitmapFromScan0(COVER_CACHE_PX, COVER_CACHE_PX, 0, PIXEL_FORMAT_32BPP_ARGB, null(), &mut dst) == 0 && !dst.is_null();
    let mut dom = None;
    if ok {
        let mut g: *mut GpGraphics = null_mut();
        if GdipGetImageGraphicsContext(dst as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let side = sw.min(sh) as i32;
            let (sx, sy) = ((sw as i32 - side) / 2, (sh as i32 - side) / 2);
            GdipDrawImageRectRectI(g, src, 0, 0, COVER_CACHE_PX, COVER_CACHE_PX, sx, sy, side, side, 2, null(), 0, null_mut());
            GdipDeleteGraphics(g);
        }
        let mut samples = Vec::with_capacity(144);
        for gy in 0..12 {
            let py = (gy * 2 + 1) * COVER_CACHE_PX / 24;
            for gx in 0..12 {
                let px = (gx * 2 + 1) * COVER_CACHE_PX / 24;
                let mut argb = 0u32;
                if GdipBitmapGetPixel(dst, px, py, &mut argb) == 0 {
                    samples.push((((argb >> 16) & 0xFF) as u8, ((argb >> 8) & 0xFF) as u8, (argb & 0xFF) as u8));
                }
            }
        }
        dom = super::pro::shape::pick_vibrant_rgb(&samples);
    }
    GdipDisposeImage(src);
    drop(stream);
    ok.then_some((dst as isize, dom))
}

pub(super) unsafe fn cached_cover_image(track_key: &str, cover_file: &str) -> *mut GpImage {
    if track_key.is_empty() {
        if let Some((_, old, _)) = COVER_IMG.with_borrow_mut(Option::take) {
            if old != 0 { GdipDisposeImage(old as *mut GpImage); }
        }
        return null_mut();
    }
    if let Some(ptr) = COVER_IMG.with_borrow(|c| c.as_ref().filter(|(k, p, _)| k == track_key && *p != 0).map(|(_, p, _)| *p)) {
        return ptr as *mut GpImage;
    }
    if let Some((_, old, _)) = COVER_IMG.with_borrow_mut(Option::take) {
        if old != 0 { GdipDisposeImage(old as *mut GpImage); }
    }
    let created = media_pub::with_cover_bytes(track_key, |bytes| decode_cover_bitmap(bytes))
        .flatten()
        .or_else(|| {
            if cover_file.is_empty() { return None; }
            let path = winrust_common::luna::media::media_cover_path(cover_file)?;
            let bytes = std::fs::read(path).ok()?;
            decode_cover_bitmap(&bytes)
        });
    // Never negative-cache misses so delayed thumbnails render immediately once ready.
    if let Some((ptr, dom)) = created.filter(|&(p, _)| p != 0) {
        COVER_IMG.with_borrow_mut(|c| *c = Some((track_key.to_string(), ptr, dom)));
        return ptr as *mut GpImage;
    }
    null_mut()
}

/// Returns the vibrant dominant color extracted from the active track's cover art (as COLORREF).
pub(super) unsafe fn cover_accent_color(track_key: &str, cover_file: &str) -> Option<u32> {
    if track_key.is_empty() { return None; }
    let _ = cached_cover_image(track_key, cover_file);
    COVER_IMG.with_borrow(|c| c.as_ref().filter(|(k, p, _)| k == track_key && *p != 0).and_then(|(_, _, col)| *col))
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_cover_or_badge(dc: HDC, r: RECT, track_key: &str, cover_file: &str, radius_d: f32, bg: u32, accent: u32, art_font: HFONT) {
    let img = cached_cover_image(track_key, cover_file);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if !img.is_null() && w > 0 && h > 0 {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            let (mut path, d) = (null_mut(), radius_d.min(w as f32).min(h as f32).max(1.0));
            let (x, y, wf, hf) = (r.left as f32, r.top as f32, w as f32, h as f32);
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + wf - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + wf - d, y + hf - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + hf - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            GdipSetClipPath(g, path, CombineModeReplace);
            GdipDrawImageRectRectI(g, img, r.left, r.top, w, h, 0, 0, COVER_CACHE_PX, COVER_CACHE_PX, 2, null(), 0, null_mut());
            GdipResetClip(g);
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
            return;
        }
    }
    round_fill(dc, r, mix(bg, accent, 0.28), radius_d);
    SelectObject(dc, art_font);
    text(dc, G_NOTE, r, accent, DT_CENTER);
}

fn track_title(m: &crate::quick::Media) -> &str {
    if !m.title.is_empty() { return &m.title; }
    t!("Без названия", "Untitled", ar: "بلا عنوان", ja: "タイトルなし", pt: "Sem título", zh: "无标题", es: "Sin título", de: "Ohne Titel", fr: "Sans titre", tr: "Başlıksız", tw: "未命名", uk: "Без назви", pl: "Bez tytułu")
}

unsafe fn draw_compact_pill(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, m: &crate::quick::Media, phase: f32, fonts: &Fonts, (bg, white, _, accent): (u32, u32, u32, u32)) {
    let art_s = sc(26).max(16);
    let art = RECT { left: sc(7), top: mid - art_s / 2, right: sc(7) + art_s, bottom: mid - art_s / 2 + art_s };
    draw_cover_or_badge(dc, art, &m.track_key, &m.cover_file, art_s as f32 * 0.65, bg, accent, fonts.glyph);
    equalizer(dc, w - sc(30), mid, phase, accent);
    SelectObject(dc, fonts.semi);
    text(dc, track_title(m), RECT { left: art.right + sc(9), top: top_pad, right: w - sc(36), bottom: h }, white, DT_LEFT);
}

unsafe fn draw_expanded_player(dc: HDC, w: i32, h: i32, top_pad: i32, m: &crate::quick::Media, phase: f32, hot: Option<Btn>, hot_f: f32, fonts: &Fonts, (bg, white, dim, accent): (u32, u32, u32, u32)) {
    let wash = |k: f32| mix(bg, white, k);
    let btns = buttons(w, h);
    if let Some((r, _)) = btns.iter().find(|(_, b)| *b == Btn::Source).filter(|_| hot == Some(Btn::Source) && has_controls(h)) {
        round_fill(dc, *r, wash(0.08), sc(20) as f32);
    }
    let art = RECT { left: sc(14), top: top_pad + sc(12), right: sc(54), bottom: top_pad + sc(52) };
    draw_cover_or_badge(dc, art, &m.track_key, &m.cover_file, sc(18) as f32, bg, accent, fonts.art);
    let right = w - sc(if m.playing { 44 } else { 16 });
    SelectObject(dc, fonts.title);
    text(dc, track_title(m), RECT { left: sc(64), top: top_pad + sc(13), right, bottom: top_pad + sc(32) }, white, DT_LEFT);
    SelectObject(dc, fonts.small);
    let sub = luna_lyrics::subtitle_text(m, hot);
    text(dc, &sub, RECT { left: sc(64), top: top_pad + sc(32), right, bottom: top_pad + sc(49) }, dim, DT_LEFT);
    if m.playing { equalizer(dc, w - sc(36), top_pad + sc(32), phase, accent); }
    if !has_controls(h) { return; }
    let (pos, seek_cy) = (pos_now(m), top_pad + sc(67));
    SelectObject(dc, fonts.small);
    text(dc, &mmss(pos), RECT { left: sc(14), top: seek_cy - sc(9), right: sc(48), bottom: seek_cy + sc(9) }, dim, DT_LEFT);
    let rem = if m.len > 0 { format!("-{}", mmss((m.len - pos).max(0))) } else { String::new() };
    text(dc, &rem, RECT { left: w - sc(48), top: seek_cy - sc(9), right: w - sc(14), bottom: seek_cy + sc(9) }, dim, DT_RIGHT);
    for (r, b) in &btns {
        let (hk, d) = (if hot == Some(*b) { hot_f.clamp(0.0, 1.0) } else { 0.0 }, (r.bottom - r.top) as f32);
        match b {
            Btn::Seek => {
                let th = sc((4.0 + 2.0 * hk).round() as i32).max(2);
                let bar = RECT { left: r.left, top: seek_cy - th / 2, right: r.right, bottom: seek_cy - th / 2 + th };
                round_fill(dc, bar, wash(0.20), th as f32);
                if m.len > 0 {
                    let x = r.left + ((r.right - r.left) as i64 * pos / m.len) as i32;
                    round_fill(dc, RECT { right: x.max(r.left + th), ..bar }, mix(white, accent, hk), th as f32);
                }
            }
            Btn::Lyrics => {
                let active = luna_lyrics::is_open();
                if active || hk > 0.01 { round_fill(dc, *r, if active { mix(bg, accent, 0.30) } else { wash(0.16 * hk) }, d); }
                SelectObject(dc, fonts.glyph);
                text(dc, G_LYRICS, *r, if active { accent } else if hk > 0.01 { white } else { dim }, DT_CENTER);
            }
            Btn::Prev | Btn::Next => {
                if hk > 0.01 { round_fill(dc, *r, wash(0.14 * hk), d); }
                SelectObject(dc, fonts.glyph);
                text(dc, if *b == Btn::Prev { "\u{E892}" } else { "\u{E893}" }, *r, if hk > 0.01 { white } else { dim }, DT_CENTER);
            }
            Btn::Play => {
                if hk > 0.01 { round_fill(dc, *r, wash(0.16 * hk), d); }
                SelectObject(dc, fonts.art);
                text(dc, if m.playing { "\u{E769}" } else { "\u{E768}" }, *r, mix(white, accent, hk * 0.5), DT_CENTER);
            }
            Btn::Output => {
                if hk > 0.01 { round_fill(dc, *r, wash(0.16 * hk), d); }
                SelectObject(dc, fonts.glyph);
                text(dc, G_OUTPUT, *r, if hk > 0.01 { white } else { dim }, DT_CENTER);
            }
            _ => {}
        }
    }
    if luna_lyrics::is_open() && h > top_pad + sc(150) {
        let pane = RECT { left: sc(14), top: top_pad + sc(126), right: w - sc(14), bottom: h - sc(8) };
        luna_lyrics::draw_pane(dc, pane, &m.track_key, pos, fonts, (bg, white, dim, accent));
    }
}

/// Renders Luna's compact playing pill or expanded 3-row media player. Returns `true` when it handled the frame.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw(
    dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, lh: f32, m: Option<&crate::quick::Media>,
    alert: bool, phase: f32, hot: Option<Btn>, hot_f: f32, fonts: &Fonts, colors: (u32, u32, u32, u32),
) -> bool {
    if !crate::luna::active() || alert { return false; }
    let Some(m) = m else { return false; };
    if lh > (COMPACT.1 + EXPANDED_IDLE.1) / 2.0 {
        draw_expanded_player(dc, w, h, top_pad, m, phase, hot, hot_f, fonts, colors);
        return true;
    }
    if m.playing && h > sc(18) && ST.with_borrow(|s| s.timer_end == 0) {
        draw_compact_pill(dc, w, h, top_pad, mid, m, phase, fonts, colors);
        return true;
    }
    false
}
