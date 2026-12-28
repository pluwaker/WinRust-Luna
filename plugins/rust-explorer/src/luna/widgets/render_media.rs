//! IslandApp OLED renderers for `NowPlaying` (warm cover glow, centered art, red-pink scrubber, white Play) & `RecordPlayer`.
use winrust_common::{luna::{WidgetInstance, media::MediaSnapshot, media_prefs, tokens}, t};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::*}};

use super::{
    super::data::{media, photo_cache::CachedPhoto},
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
    surface_oled::{
        OLED_MUTED_RGB, OLED_ROSE_END_RGB, OLED_ROSE_START_RGB, OLED_TEXT_RGB,
        draw_h_grad_round_rect, draw_oled_card_bg, sample_cover_glow,
    },
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const WARN_ARGB: u32 = 0xFFFFB020;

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
        _ => {}
    }
}

fn draw_play_pause(c: &Canvas, r: RECT, playing: bool, argb: u32) {
    let (cx, cy) = ((r.left + r.right) as f32 * 0.5, (r.top + r.bottom) as f32 * 0.5);
    let s = ((r.bottom - r.top) as f32 * 0.34).max(6.0);
    if playing {
        let bw = (s * 0.40).max(3.0);
        let gap = (s * 0.28).max(2.5);
        c.fill_round_rect(cx - gap * 0.5 - bw, cy - s * 0.68, bw, s * 1.36, 1.5, argb);
        c.fill_round_rect(cx + gap * 0.5, cy - s * 0.68, bw, s * 1.36, 1.5, argb);
    } else {
        fill_poly(c, &[PointF { X: cx - s * 0.36, Y: cy - s * 0.68 }, PointF { X: cx + s * 0.72, Y: cy }, PointF { X: cx - s * 0.36, Y: cy + s * 0.68 }], argb);
    }
}

fn draw_music_badge(c: &Canvas, glow_rgb: u32, r: RECT, rad_dip: i32) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    c.fill_round_rect(r.left as f32, r.top as f32, w, h, c.px(rad_dip) as f32, tokens::argb(glow_rgb, 48));
    c.stroke_round_rect(r.left as f32, r.top as f32, w, h, c.px(rad_dip) as f32, 1.0, tokens::argb(glow_rgb, 110));
    c.draw_text("\u{266B}", r, (h as i32 / 2).clamp(16, 40), 600, OLED_TEXT_RGB, CENTER_VCENTER);
}

fn blit_scaled_alpha(dst: &Canvas, pic: &CachedPhoto, r: RECT, rad_dip: i32, alpha: f32) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if let Some(sub) = Canvas::new(w, h, dst.dpi) {
        if alpha >= 0.99 {
            sub.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, rad_dip);
        } else {
            let scaled: Vec<u8> = pic.bgra.iter().map(|&b| ((b as f32) * alpha.clamp(0.0, 1.0)).round() as u8).collect();
            sub.draw_pbgra_rounded(&scaled, pic.w as i32, pic.h as i32, rad_dip);
        }
        dst.blit_canvas(&sub, r.left, r.top);
    }
}

fn draw_cover_crossfade(c: &Canvas, glow_rgb: u32, r: RECT, rad_dip: i32, cover: Option<&CachedPhoto>, prev: Option<&CachedPhoto>, alpha: f32) {
    if cover.is_none() && prev.is_none() {
        draw_music_badge(c, glow_rgb, r, rad_dip);
        return;
    }
    if alpha < 0.99 {
        if let Some(old) = prev { blit_scaled_alpha(c, old, r, rad_dip, 1.0 - alpha); }
    }
    if let Some(pic) = cover { blit_scaled_alpha(c, pic, r, rad_dip, alpha); }
}

fn draw_source_badge(c: &Canvas, app_id: &str, max_r: i32, y: i32) {
    let name = media_prefs::friendly_source_name(app_id);
    if name.is_empty() { return; }
    let bw = c.px((name.chars().count() as i32 * 5 + 14).clamp(40, 96)).min((c.w / 3).max(36));
    let bh = c.px(16);
    let r = rect(max_r - bw, y, max_r, y + bh);
    c.fill_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, c.px(8) as f32, tokens::argb(0xFFFFFF, 22));
    c.draw_text(&name, r, c.px(8), 600, OLED_MUTED_RGB, CENTER_VCENTER);
}

fn warning_text(s: &MediaSnapshot) -> Option<&str> {
    if s.pinned_missing { Some(t!("Источник недоступен", "Source unavailable", tw: "來源無法使用")) }
    else if !s.last_error.trim().is_empty() { Some(s.last_error.trim()) }
    else { None }
}

#[allow(clippy::too_many_arguments)]
fn draw_scrubber_and_transport(
    c: &Canvas, snap: &MediaSnapshot, pos_ms: i64, seek_override: Option<i32>,
    bar_y: i32, pad: i32, btn_y: i32, play_sz: i32, vis: impl Fn(usize) -> HitVisual, hits: &mut Vec<HitRegion>,
) {
    let len = snap.len_ms.max(0);
    let seekable = snap.can_seek && len > 0;
    let shown_pos = if seekable {
        if let Some(pm) = seek_override { (len as f64 * (pm as f64 / 1000.0)).round() as i64 } else { pos_ms }
    } else { pos_ms };
    let bar_h = c.px(4).max(4);
    let bw = (c.w - pad * 2).max(1) as f32;
    let frac = if len > 0 {
        if let Some(pm) = seek_override { (pm as f32 / 1000.0).clamp(0.0, 1.0) }
        else { (pos_ms as f32 / len as f32).clamp(0.0, 1.0) }
    } else { 0.0 };
    if seekable {
        hits.push(HitRegion { rect: rect(pad, bar_y - c.px(6), c.w - pad, bar_y + bar_h + c.px(6)), action: HitAction::MediaSeek });
    }
    c.fill_round_rect(pad as f32, bar_y as f32, bw, bar_h as f32, bar_h as f32 * 0.5, tokens::argb(0xFFFFFF, 34));
    let fw = (bw * frac).max(if frac > 0.0 { bar_h as f32 } else { 0.0 });
    if fw > 0.0 {
        draw_h_grad_round_rect(c, pad as f32, bar_y as f32, fw, bar_h as f32, bar_h as f32 * 0.5, tokens::argb(OLED_ROSE_START_RGB, 255), tokens::argb(OLED_ROSE_END_RGB, 255));
    }
    let dot_r = c.px(4).max(4) as f32;
    c.fill_circle(pad as f32 + fw, bar_y as f32 + bar_h as f32 * 0.5, dot_r, tokens::argb(OLED_TEXT_RGB, 255));

    let ty = bar_y + bar_h + c.px(2);
    let t_tot = if len > 0 { format!("-{}", media::format_time_ms((len - shown_pos).max(0))) } else { "--:--".into() };
    c.draw_text(&media::format_time_ms(shown_pos), rect(pad, ty, c.w / 2, ty + c.px(12)), c.px(9), 500, OLED_MUTED_RGB, LEFT_VCENTER);
    c.draw_text(&t_tot, rect(c.w / 2, ty, c.w - pad, ty + c.px(12)), c.px(9), 500, OLED_MUTED_RGB, RIGHT_VCENTER);

    let (cx, gap, side_sz) = (c.w / 2, c.px(16), (play_sz - c.px(6)).max(24));
    let side_y = btn_y + (play_sz - side_sz) / 2;
    let items: [(RECT, HitAction, bool, bool); 3] = [
        (rect(cx - play_sz / 2 - gap - side_sz, side_y, cx - play_sz / 2 - gap, side_y + side_sz), HitAction::MediaPrev, snap.can_prev, false),
        (rect(cx - play_sz / 2, btn_y, cx + play_sz / 2, btn_y + play_sz), HitAction::MediaPlayPause, snap.can_play_pause, true),
        (rect(cx + play_sz / 2 + gap, side_y, cx + play_sz / 2 + gap + side_sz, side_y + side_sz), HitAction::MediaNext, snap.can_next, false),
    ];
    for (r, act, enabled, primary) in items {
        let v = vis(hits.len());
        if primary {
            let a = if !enabled { 90 } else if v.pressed { 210 } else { 255 };
            c.fill_circle((r.left + r.right) as f32 * 0.5, (r.top + r.bottom) as f32 * 0.5, (play_sz as f32) * 0.5 * (1.0 - if v.pressed { 0.05 } else { 0.0 }), tokens::argb(OLED_TEXT_RGB, a));
            draw_play_pause(c, r, snap.playing, tokens::argb(0x0B0C0E, if enabled { 255 } else { 120 }));
        } else {
            let bg_a = if v.pressed { 54 } else { (v.hover_t * 32.0).round() as u8 };
            if bg_a > 0 { c.fill_circle((r.left + r.right) as f32 * 0.5, (r.top + r.bottom) as f32 * 0.5, (side_sz as f32) * 0.5, tokens::argb(0xFFFFFF, bg_a)); }
            draw_transport_glyph(c, r, act.clone(), tokens::argb(if enabled { OLED_TEXT_RGB } else { OLED_MUTED_RGB }, if enabled { 245 } else { 110 }));
        }
        if enabled { hits.push(HitRegion { rect: r, action: act }); }
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_now_playing(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, cover: Option<&CachedPhoto>, seek_override: Option<i32>, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    render_now_playing_anim(c, pal, w, snap, pos_ms, cover, None, 1.0, seek_override, 0.0, vis)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_now_playing_anim(
    c: &Canvas, pal: &Palette, _w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, cover: Option<&CachedPhoto>, prev_cover: Option<&CachedPhoto>, cover_alpha: f32,
    seek_override: Option<i32>, hover_t: f32, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    let glow_rgb = sample_cover_glow(cover, 0xFF6B3D);
    draw_oled_card_bg(c, pal, Some(glow_rgb), (0.50, 0.28), 88, hover_t);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) else {
        let sz = c.px(46);
        draw_music_badge(c, glow_rgb, rect(c.w / 2 - sz / 2, c.h / 2 - sz + c.px(6), c.w / 2 + sz / 2, c.h / 2 + c.px(6)), 12);
        c.draw_text(t!("Нет активного воспроизведения", "Nothing playing", tw: "目前沒有播放內容"), rect(pad, c.h / 2 + c.px(16), c.w - pad, c.h / 2 + c.px(38)), c.px(12), 400, OLED_MUTED_RGB, CENTER_VCENTER);
        return hits;
    };

    draw_source_badge(c, &s.app_id, c.w - pad, c.px(10));
    let tall = c.h >= c.px(240);
    let art_sz = if tall { c.px(124).min(c.w - pad * 4) } else { c.px(46).min(c.h / 3) };
    let art_y = if tall { c.px(26) } else { c.px(10) };
    let art_r = rect((c.w - art_sz) / 2, art_y, (c.w + art_sz) / 2, art_y + art_sz);
    draw_cover_crossfade(c, glow_rgb, art_r, if tall { 16 } else { 10 }, cover, prev_cover, cover_alpha);

    let play_sz = if tall { c.px(46) } else { c.px(34) };
    let btn_y = c.h - c.px(10) - play_sz;
    let bar_y = btn_y - c.px(22);
    let title_y = art_r.bottom + if tall { c.px(16) } else { c.px(3) };
    let title_r = rect(pad, title_y, c.w - pad, title_y + c.px(if tall { 22 } else { 18 }));
    c.draw_text(&s.title, title_r, c.px(if tall { 16 } else { 13 }), 700, OLED_TEXT_RGB, CENTER_VCENTER);
    hits.push(HitRegion { rect: title_r, action: HitAction::MediaOpenSource });
    let artist_y = title_r.bottom;
    let src_name = media_prefs::friendly_source_name(&s.app_id);
    let sub = if s.artist.trim().is_empty() { src_name.as_str() } else { s.artist.as_str() };
    c.draw_text(sub, rect(pad, artist_y, c.w - pad, artist_y + c.px(15)), c.px(if tall { 12 } else { 10 }), 400, OLED_MUTED_RGB, CENTER_VCENTER);
    if tall {
        if let Some(warn) = warning_text(s) {
            c.draw_text(warn, rect(pad, artist_y + c.px(16), c.w - pad, artist_y + c.px(30)), c.px(10), 500, WARN_ARGB, CENTER_VCENTER);
        }
    }
    draw_scrubber_and_transport(c, s, pos_ms, seek_override, bar_y, pad, btn_y, play_sz, vis, &mut hits);
    hits
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_record_player(
    c: &Canvas, pal: &Palette, _w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, cover: Option<&CachedPhoto>, seek_override: Option<i32>, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    let glow_rgb = sample_cover_glow(cover, pal.accent);
    draw_oled_card_bg(c, pal, Some(glow_rgb), (0.50, 0.34), 72, 0.0);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.36);
    let r = (c.w.min(c.h) as f32 * 0.28).max(24.0);
    c.fill_circle(cx, cy, r, tokens::argb(0x101116, 255));
    for frac in [0.96_f32, 0.80, 0.64, 0.48] { c.stroke_arc(cx, cy, r * frac, 1.0, 0.0, 360.0, tokens::argb(0xFFFFFF, 26)); }
    let lbl_r = (r * 0.38).max(12.0);
    if let Some(pic) = cover {
        let d = (lbl_r * 2.0).round() as i32;
        blit_scaled_alpha(c, pic, rect((cx - lbl_r).round() as i32, (cy - lbl_r).round() as i32, (cx + lbl_r).round() as i32, (cy + lbl_r).round() as i32), d / 2, 1.0);
    } else { c.fill_circle(cx, cy, lbl_r, tokens::argb(glow_rgb, 230)); }
    c.fill_circle(cx, cy, (r * 0.08).max(3.0), tokens::argb(0x0B0C0E, 255));

    let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) else {
        c.draw_text(t!("Нет активного воспроизведения", "Nothing playing", tw: "目前沒有播放內容"), rect(pad, c.h - pad - c.px(26), c.w - pad, c.h - pad), c.px(11), 400, OLED_MUTED_RGB, CENTER_VCENTER);
        return hits;
    };
    let play_sz = c.px(32);
    let btn_y = c.h - pad - play_sz;
    let bar_y = btn_y - c.px(22);
    draw_source_badge(c, &s.app_id, c.w - pad, pad);
    let title_r = rect(pad, bar_y - c.px(42), c.w - pad, bar_y - c.px(22));
    c.draw_text(&s.title, title_r, c.px(13), 700, OLED_TEXT_RGB, CENTER_VCENTER);
    hits.push(HitRegion { rect: title_r, action: HitAction::MediaOpenSource });
    c.draw_text(&s.artist, rect(pad, bar_y - c.px(22), c.w - pad, bar_y - c.px(8)), c.px(11), 400, OLED_MUTED_RGB, CENTER_VCENTER);
    draw_scrubber_and_transport(c, s, pos_ms, seek_override, bar_y, pad, btn_y, play_sz, vis, &mut hits);
    hits
}
