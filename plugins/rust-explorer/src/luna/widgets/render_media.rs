//! Renderers for `NowPlaying` and `RecordPlayer` using real GSMTC snapshots, cover art, and vector transport icons.
use winrust_common::{luna::{WidgetInstance, media::MediaSnapshot, media_prefs, tokens}, t};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::*}};

use super::{
    super::data::{media, photo_cache::CachedPhoto},
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn fill_poly(c: &Canvas, pts: &[PointF], argb: u32) {
    unsafe {
        c.with_graphics(|g| {
            let mut br: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() {
                GdipFillPolygon(g, br as *mut GpBrush, pts.as_ptr(), pts.len() as i32, FillModeAlternate);
                GdipDeleteBrush(br as *mut GpBrush);
            }
        });
    }
}

fn draw_transport_glyph(c: &Canvas, r: RECT, kind: HitAction, argb: u32) {
    let (cx, cy) = ((r.left + r.right) as f32 * 0.5, (r.top + r.bottom) as f32 * 0.5);
    let s = ((r.bottom - r.top) as f32 * 0.34).max(5.0);
    match kind {
        HitAction::MediaPrev => {
            c.fill_round_rect(cx - s * 0.78, cy - s * 0.62, 2.0, s * 1.24, 1.0, argb);
            fill_poly(c, &[PointF { X: cx - s * 0.45, Y: cy }, PointF { X: cx + s * 0.65, Y: cy - s * 0.62 }, PointF { X: cx + s * 0.65, Y: cy + s * 0.62 }], argb);
        }
        HitAction::MediaNext => {
            fill_poly(c, &[PointF { X: cx + s * 0.45, Y: cy }, PointF { X: cx - s * 0.65, Y: cy - s * 0.62 }, PointF { X: cx - s * 0.65, Y: cy + s * 0.62 }], argb);
            c.fill_round_rect(cx + s * 0.78 - 2.0, cy - s * 0.62, 2.0, s * 1.24, 1.0, argb);
        }
        HitAction::MediaPlayPause => {} // handled by `draw_play_pause`
        _ => {}
    }
}

fn draw_play_pause(c: &Canvas, r: RECT, playing: bool, argb: u32) {
    let (cx, cy) = ((r.left + r.right) as f32 * 0.5, (r.top + r.bottom) as f32 * 0.5);
    let s = ((r.bottom - r.top) as f32 * 0.36).max(6.0);
    if playing {
        let bw = (s * 0.42).max(3.0);
        let gap = (s * 0.28).max(2.5);
        c.fill_round_rect(cx - gap * 0.5 - bw, cy - s * 0.72, bw, s * 1.44, 1.5, argb);
        c.fill_round_rect(cx + gap * 0.5, cy - s * 0.72, bw, s * 1.44, 1.5, argb);
    } else {
        fill_poly(c, &[PointF { X: cx - s * 0.42, Y: cy - s * 0.72 }, PointF { X: cx + s * 0.72, Y: cy }, PointF { X: cx - s * 0.42, Y: cy + s * 0.72 }], argb);
    }
}

fn btn_bg(pal: &Palette, base_alpha: u8, vis: HitVisual) -> u32 {
    if vis.pressed { tokens::argb(pal.accent, 95) }
    else { tokens::argb(0xFFFFFF, base_alpha.saturating_add((vis.hover_t * 36.0).round() as u8)) }
}

fn draw_music_badge(c: &Canvas, pal: &Palette, r: RECT) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    c.fill_round_rect(r.left as f32, r.top as f32, w, h, c.px(12) as f32, tokens::argb(pal.accent, 42));
    c.stroke_round_rect(r.left as f32, r.top as f32, w, h, c.px(12) as f32, 1.0, tokens::argb(pal.accent, 110));
    c.draw_text("\u{266B}", r, (h as i32 / 2).clamp(16, 36), 600, pal.accent, CENTER_VCENTER);
}

fn draw_cover_or_badge(c: &Canvas, pal: &Palette, r: RECT, cover: Option<&CachedPhoto>) {
    if let Some(pic) = cover {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if let Some(sub) = Canvas::new(w, h, c.dpi) {
            sub.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, 12);
            c.blit_canvas(&sub, r.left, r.top);
            return;
        }
    }
    draw_music_badge(c, pal, r);
}

const WARN_ARGB: u32 = 0xFFFFB020;

fn draw_source_badge(c: &Canvas, pal: &Palette, app_id: &str, max_r: i32, y: i32) -> i32 {
    let name = media_prefs::friendly_source_name(app_id);
    if name.is_empty() { return max_r; }
    let bw = (name.chars().count() as i32 * 6 + 14).clamp(44, 112);
    let bw = c.px(bw).min((c.w / 3).max(40));
    let bh = c.px(18);
    let r = rect(max_r - bw, y, max_r, y + bh);
    c.fill_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, 26));
    c.draw_text(&name, r, c.px(9), 500, pal.fg, CENTER_VCENTER);
    r.left - c.px(6)
}

fn warning_text(s: &MediaSnapshot) -> Option<&str> {
    if s.pinned_missing { Some(t!("Источник недоступен", "Source unavailable", tw: "來源無法使用")) }
    else if !s.last_error.trim().is_empty() { Some(s.last_error.trim()) }
    else { None }
}

#[allow(clippy::too_many_arguments)]
fn draw_progress_and_transport(
    c: &Canvas, pal: &Palette, snap: &MediaSnapshot, pos_ms: i64, seek_override: Option<i32>,
    bar_y: i32, pad: i32, btn_y: i32, btn_h: i32, vis: impl Fn(usize) -> HitVisual, hits: &mut Vec<HitRegion>,
) {
    let len = snap.len_ms.max(0);
    let seekable = snap.can_seek && len > 0;
    let shown_pos = if seekable {
        if let Some(pm) = seek_override { (len as f64 * (pm as f64 / 1000.0)).round() as i64 } else { pos_ms }
    } else { pos_ms };
    let bar_h = c.px(4).max(3);
    if seekable {
        let frac = if let Some(pm) = seek_override { (pm as f32 / 1000.0).clamp(0.0, 1.0) }
            else { (pos_ms as f32 / len as f32).clamp(0.0, 1.0) };
        let sv = vis(hits.len());
        hits.push(HitRegion { rect: rect(pad, bar_y - c.px(6), c.w - pad, bar_y + bar_h + c.px(6)), action: HitAction::MediaSeek });
        let bw = (c.w - pad * 2).max(1) as f32;
        c.fill_round_rect(pad as f32, bar_y as f32, bw, bar_h as f32, bar_h as f32 * 0.5, tokens::argb(0xFFFFFF, 44));
        let fw = (bw * frac).max(if frac > 0.0 { bar_h as f32 } else { 0.0 });
        if fw > 0.0 { c.fill_round_rect(pad as f32, bar_y as f32, fw, bar_h as f32, bar_h as f32 * 0.5, tokens::argb(pal.accent, 255)); }
        if sv.hover_t > 0.05 || seek_override.is_some() {
            let kr = c.px(5).max(4) as f32 * (0.8 + 0.3 * sv.hover_t.max(if seek_override.is_some() { 1.0 } else { 0.0 }));
            c.fill_circle(pad as f32 + fw, bar_y as f32 + bar_h as f32 * 0.5, kr, tokens::argb(pal.fg, 255));
        }
    }
    let ty = bar_y + bar_h + c.px(3);
    let t_tot = if len > 0 { format!("-{}", media::format_time_ms((len - shown_pos).max(0))) } else { "--:--".into() };
    c.draw_text(&media::format_time_ms(shown_pos), rect(pad, ty, c.w / 2, ty + c.px(14)), c.px(10), 400, pal.muted, LEFT_VCENTER);
    c.draw_text(&t_tot, rect(c.w / 2, ty, c.w - pad, ty + c.px(14)), c.px(10), 400, pal.muted, RIGHT_VCENTER);

    let (cx, gap, side_w, play_w) = (c.w / 2, c.px(12), c.px(34), c.px(42));
    let items: [(RECT, HitAction, bool, bool); 3] = [
        (rect(cx - play_w / 2 - gap - side_w, btn_y, cx - play_w / 2 - gap, btn_y + btn_h), HitAction::MediaPrev, snap.can_prev, false),
        (rect(cx - play_w / 2, btn_y, cx + play_w / 2, btn_y + btn_h), HitAction::MediaPlayPause, snap.can_play_pause, true),
        (rect(cx + play_w / 2 + gap, btn_y, cx + play_w / 2 + gap + side_w, btn_y + btn_h), HitAction::MediaNext, snap.can_next, false),
    ];
    for (r, act, enabled, primary) in items {
        let v = vis(hits.len());
        let fill = if primary {
            if v.pressed { tokens::argb(pal.accent, 200) } else { tokens::argb(pal.accent, 230u8.saturating_add((v.hover_t * 25.0).round() as u8)) }
        } else { btn_bg(pal, 20, v) };
        let fg = tokens::argb(if !enabled { pal.muted } else if primary { pal.on_accent } else { pal.fg }, if enabled { 255 } else { 120 });
        c.fill_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, (btn_h / 2) as f32, if enabled { fill } else { tokens::argb(0xFFFFFF, 10) });
        if primary { draw_play_pause(c, r, snap.playing, fg); } else { draw_transport_glyph(c, r, act.clone(), fg); }
        if enabled { hits.push(HitRegion { rect: r, action: act }); }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_now_playing(
    c: &Canvas, pal: &Palette, _w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, cover: Option<&CachedPhoto>, seek_override: Option<i32>, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) else {
        let sz = c.px(42);
        draw_music_badge(c, pal, rect(c.w / 2 - sz / 2, c.h / 2 - sz + c.px(8), c.w / 2 + sz / 2, c.h / 2 + c.px(8)));
        c.draw_text(t!("Нет активного воспроизведения", "Nothing playing", tw: "目前沒有播放內容"), rect(pad, c.h / 2 + c.px(18), c.w - pad, c.h / 2 + c.px(42)), c.px(12), 400, pal.muted, CENTER_VCENTER);
        return hits;
    };
    let art = c.px(56).min(c.h / 2 - pad);
    let art_r = rect(pad, pad, pad + art, pad + art);
    draw_cover_or_badge(c, pal, art_r, cover);
    let tx = art_r.right + c.px(12);
    let title_right = draw_source_badge(c, pal, &s.app_id, c.w - pad, pad + c.px(6));
    let title_r = rect(tx, pad + c.px(2), title_right.max(tx + c.px(40)), pad + c.px(26));
    let tv = vis(hits.len());
    if tv.hover_t > 0.05 {
        c.fill_round_rect(title_r.left as f32 - 4.0, title_r.top as f32, (title_r.right - title_r.left) as f32 + 4.0, (title_r.bottom - title_r.top) as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, (tv.hover_t * 24.0).round() as u8));
    }
    c.draw_text(&s.title, title_r, c.px(14), 600, pal.fg, LEFT_VCENTER);
    hits.push(HitRegion { rect: title_r, action: HitAction::MediaOpenSource });
    let src_name = media_prefs::friendly_source_name(&s.app_id);
    let sub = if s.artist.trim().is_empty() { src_name.as_str() } else { s.artist.as_str() };
    c.draw_text(sub, rect(tx, pad + c.px(26), c.w - pad, pad + c.px(44)), c.px(12), 400, pal.muted, LEFT_VCENTER);
    if let Some(warn) = warning_text(s) {
        c.draw_text(warn, rect(tx, pad + c.px(44), c.w - pad, pad + c.px(60)), c.px(10), 500, WARN_ARGB, LEFT_VCENTER);
    }
    let btn_h = c.px(32);
    let btn_y = c.h - pad - btn_h;
    draw_progress_and_transport(c, pal, s, pos_ms, seek_override, btn_y - c.px(26), pad, btn_y, btn_h, vis, &mut hits);
    hits
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_record_player(
    c: &Canvas, pal: &Palette, _w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, cover: Option<&CachedPhoto>, seek_override: Option<i32>, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.36);
    let r = (c.w.min(c.h) as f32 * 0.28).max(24.0);
    c.fill_circle(cx, cy, r, tokens::argb(0x101014, 255));
    for frac in [0.96_f32, 0.80, 0.64, 0.48] { c.stroke_arc(cx, cy, r * frac, 1.0, 0.0, 360.0, tokens::argb(0xFFFFFF, 26)); }
    let lbl_r = (r * 0.38).max(12.0);
    if let Some(pic) = cover {
        let d = (lbl_r * 2.0).round() as i32;
        if let Some(sub) = Canvas::new(d, d, c.dpi) {
            sub.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, d / 2);
            c.blit_canvas(&sub, (cx - lbl_r).round() as i32, (cy - lbl_r).round() as i32);
        }
    } else { c.fill_circle(cx, cy, lbl_r, tokens::argb(pal.accent, 230)); }
    c.fill_circle(cx, cy, (r * 0.08).max(3.0), tokens::argb(pal.on_accent, 255));

    let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) else {
        c.draw_text(t!("Нет активного воспроизведения", "Nothing playing", tw: "目前沒有播放內容"), rect(pad, c.h - pad - c.px(26), c.w - pad, c.h - pad), c.px(11), 400, pal.muted, CENTER_VCENTER);
        return hits;
    };
    let btn_h = c.px(28);
    let btn_y = c.h - pad - btn_h;
    let bar_y = btn_y - c.px(24);
    let _ = draw_source_badge(c, pal, &s.app_id, c.w - pad, pad);
    let title_r = rect(pad, bar_y - c.px(44), c.w - pad, bar_y - c.px(24));
    c.draw_text(&s.title, title_r, c.px(13), 600, pal.fg, CENTER_VCENTER);
    hits.push(HitRegion { rect: title_r, action: HitAction::MediaOpenSource });
    c.draw_text(&s.artist, rect(pad, bar_y - c.px(24), c.w - pad, bar_y - c.px(9)), c.px(11), 400, pal.muted, CENTER_VCENTER);
    if let Some(warn) = warning_text(s) {
        c.draw_text(warn, rect(pad, bar_y - c.px(59), c.w - pad, bar_y - c.px(45)), c.px(10), 500, WARN_ARGB, CENTER_VCENTER);
    }
    draw_progress_and_transport(c, pal, s, pos_ms, seek_override, bar_y, pad, btn_y, btn_h, vis, &mut hits);
    hits
}
