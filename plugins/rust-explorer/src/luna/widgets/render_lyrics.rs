//! Renderer for the `Lyrics` Luna widget card: cover header, whole lines, dark moon backing, and C03/C04 fidelity.
use winrust_common::{
    luna::{WidgetInstance, lyrics::{self, LyricsData, LyricsSource}, media::MediaSnapshot, media_prefs, tokens},
    t,
};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
use super::{
    super::data::{media::LyricsStatus, photo_cache::CachedPhoto},
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette, is_high_contrast},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
pub(crate) const LINE_H_SYNCED: i32 = 23;
pub(crate) const LINE_H_PLAIN: i32 = 20;
const HDR_COVER_DIP: i32 = 36;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn px_at(dip: i32, dpi: u32) -> i32 { ((dip as i64 * dpi.max(96) as i64) + 48) as i32 / 96 }

/// Computes `(start, end)` visible line slice; `active == None` anchors at index `0`.
pub(crate) fn lyrics_window(len: usize, active: Option<usize>, visible: usize, manual_offset: i32) -> (usize, usize) {
    if len == 0 { return (0, 0); }
    let vis = visible.max(1).min(len);
    let max_start = (len - vis) as i32;
    let base = active.map_or(0, |a| a as i32 - (vis / 2) as i32).clamp(0, max_start);
    let start = (base + manual_offset).clamp(0, max_start) as usize;
    (start, start + vis)
}

/// Clamps a requested `manual_offset` so the visible slice stays strictly within `0..len`.
pub(crate) fn clamp_lyrics_offset(len: usize, active: Option<usize>, visible: usize, desired: i32) -> i32 {
    if len == 0 { return 0; }
    let vis = visible.max(1).min(len);
    let max_start = (len - vis) as i32;
    let base = active.map_or(0, |a| a as i32 - (vis / 2) as i32).clamp(0, max_start);
    (base + desired).clamp(0, max_start) - base
}

/// Shared visible-line count for both rendering and `WM_MOUSEWHEEL` scroll clamping.
pub(crate) fn lyrics_visible_lines(h_px: i32, dpi: u32, is_synced: bool) -> usize {
    let pad = px_at(14, dpi);
    let top = pad + px_at(HDR_COVER_DIP, dpi) + px_at(8, dpi);
    let body_h = (h_px - pad - top).max(20);
    let lh = px_at(if is_synced { LINE_H_SYNCED } else { LINE_H_PLAIN }, dpi).max(18);
    (body_h / lh).max(1) as usize
}

/// Computes seek target in `0..=1000` permille, or `None` when track duration is unknown (`<= 0`).
pub(crate) fn seek_permille(at_ms: i64, len_ms: i64) -> Option<i32> {
    if len_ms <= 0 { return None; }
    Some(((at_ms as i128 * 1000) / len_ms as i128).clamp(0, 1000) as i32)
}

/// Returns `(is_active, font_dip, font_weight)`. Never highlights when `active == None` (`C03`).
pub(crate) fn line_style(active: Option<usize>, idx: usize) -> (bool, i32, i32) {
    if active == Some(idx) { (true, 15, 700) } else { (false, 12, 400) }
}

fn draw_lyrics_bg(c: &Canvas, pal: &Palette) {
    if is_high_contrast() {
        c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
        return;
    }
    let stroke = c.px(1).max(1) as f32;
    let rad = c.px(tokens::WIDGET_RADIUS) as f32;
    let (rw, rh) = ((c.w as f32 - stroke).max(1.0), (c.h as f32 - stroke).max(1.0));
    // 92% dark card backing so lyrics remain crisp over the bright Moon wallpaper.
    c.fill_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, tokens::argb(tokens::CARD_BG, tokens::SECONDARY_ALPHA));
    c.stroke_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, stroke, pal.rim_argb);
}

fn draw_cover_thumb(c: &Canvas, pal: &Palette, r: RECT, cover: Option<&CachedPhoto>) {
    if let Some(pic) = cover {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if let Some(sub) = Canvas::new(w, h, c.dpi) {
            sub.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, 8);
            c.blit_canvas(&sub, r.left, r.top);
            return;
        }
    }
    c.fill_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, c.px(8) as f32, tokens::argb(pal.accent, 38));
    c.stroke_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, c.px(8) as f32, 1.0, tokens::argb(pal.accent, 96));
    c.draw_text("\u{266B}", r, c.px(16), 600, pal.accent, CENTER_VCENTER);
}

fn header_subtitle(snap: Option<&MediaSnapshot>, source: LyricsSource) -> String {
    if let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) {
        let friendly = media_prefs::friendly_source_name(&s.app_id);
        let artist = s.artist.trim();
        if !artist.is_empty() && !friendly.is_empty() {
            return format!("{artist} \u{00B7} {friendly}");
        }
        if !artist.is_empty() { return artist.to_string(); }
        if !friendly.is_empty() { return friendly; }
    }
    match source {
        LyricsSource::LocalOnly => t!("Локальный", "Local", tw: "本機").to_string(),
        LyricsSource::LocalThenLrclib => t!("Авто (LRCLIB)", "Auto (LRCLIB)", tw: "自動 (LRCLIB)").to_string(),
    }
}

fn draw_import_button(c: &Canvas, pal: &Palette, pad: i32, top: i32, body_h: i32, msg: &str, vis: &impl Fn(usize) -> HitVisual, hits: &mut Vec<HitRegion>) {
    let msg_y = top + body_h / 2 - c.px(26);
    c.draw_text(msg, rect(pad, msg_y, c.w - pad, msg_y + c.px(22)), c.px(13), 500, pal.muted, CENTER_VCENTER);
    let bw = c.px(136).min(c.w - pad * 2);
    let btn = rect(c.w / 2 - bw / 2, msg_y + c.px(26), c.w / 2 + bw / 2, msg_y + c.px(54));
    let bv = vis(hits.len());
    let fill = if bv.pressed { tokens::argb(pal.accent, 200) }
        else { tokens::argb(pal.accent, 228u8.saturating_add((bv.hover_t * 27.0).round() as u8)) };
    c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, fill);
    c.draw_text(t!("Добавить LRC…", "Add LRC…", tw: "新增 LRC…"), btn, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
    hits.push(HitRegion { rect: btn, action: HitAction::LyricsImport });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_lyrics(
    c: &Canvas, pal: &Palette, _w: &WidgetInstance, snap: Option<&MediaSnapshot>,
    pos_ms: i64, status: &LyricsStatus, source: LyricsSource, scroll_offset: i32,
    cover: Option<&CachedPhoto>, card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    draw_lyrics_bg(c, pal);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let art = c.px(HDR_COVER_DIP);
    let art_r = rect(pad, pad, pad + art, pad + art);
    draw_cover_thumb(c, pal, art_r, cover);

    let more_w = c.px(24);
    let more_r = rect(c.w - pad - more_w, pad + (art - more_w) / 2, c.w - pad, pad + (art + more_w) / 2);
    let tx = art_r.right + c.px(10);
    let tr_right = more_r.left - c.px(6);
    let title = snap.map(|m| m.title.trim()).filter(|s| !s.is_empty()).unwrap_or(t!("Текст песни", "Lyrics", tw: "歌詞"));
    c.draw_text(title, rect(tx, pad + c.px(1), tr_right, pad + c.px(19)), c.px(14), 600, pal.fg, LEFT_VCENTER);
    c.draw_text(&header_subtitle(snap, source), rect(tx, pad + c.px(19), tr_right, pad + c.px(35)), c.px(11), 400, pal.muted, LEFT_VCENTER);

    let sv = vis(hits.len());
    if card_hovered || sv.hover_t > 0.05 || sv.focused || sv.pressed {
        let a = if sv.pressed { 85 } else { 20u8.saturating_add((sv.hover_t * 36.0).round() as u8) };
        c.fill_round_rect(more_r.left as f32, more_r.top as f32, (more_r.right - more_r.left) as f32, (more_r.bottom - more_r.top) as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, a));
        c.draw_text("\u{22EF}", more_r, c.px(14), 600, pal.fg, CENTER_VCENTER);
    }
    hits.push(HitRegion { rect: more_r, action: HitAction::LyricsSourceToggle });

    let top = pad + art + c.px(8);
    let body_h = (c.h - pad - top).max(20);
    match status {
        LyricsStatus::Idle => {
            c.draw_text(t!("Включите музыку…", "Play music…", tw: "播放音樂…"), rect(pad, top, c.w - pad, top + body_h), c.px(12), 400, pal.muted, CENTER_VCENTER);
        }
        LyricsStatus::Loading => {
            c.draw_text(t!("Поиск текста…", "Searching lyrics…", tw: "搜尋歌詞中…"), rect(pad, top, c.w - pad, top + body_h), c.px(12), 400, pal.muted, CENTER_VCENTER);
        }
        LyricsStatus::Found { data: LyricsData::Synced(lines), .. } if !lines.is_empty() => {
            let active = lyrics::active_line_index(lines, pos_ms);
            let show_resume = scroll_offset != 0;
            let resume_h = c.px(22);
            let list_h = if show_resume { (body_h - resume_h - c.px(4)).max(20) } else { body_h };
            let line_h = c.px(LINE_H_SYNCED).max(18);
            let visible = (list_h / line_h).max(1) as usize;
            let (start, end) = lyrics_window(lines.len(), active, visible, scroll_offset);
            let can_seek = snap.is_some_and(|s| s.can_seek && s.len_ms > 0);
            for (row, idx) in (start..end).enumerate() {
                let y = top + row as i32 * line_h;
                let line_r = rect(pad, y, c.w - pad, y + line_h);
                let (is_active, fs, wt) = line_style(active, idx);
                let txt = if lines[idx].text.is_empty() { "\u{266A}" } else { lines[idx].text.as_str() };
                if can_seek {
                    let lv = vis(hits.len());
                    if lv.hover_t > 0.05 || lv.pressed {
                        let bg = if lv.pressed { tokens::argb(pal.accent, 65) } else { tokens::argb(0xFFFFFF, (lv.hover_t * 24.0).round() as u8) };
                        c.fill_round_rect(line_r.left as f32, line_r.top as f32, (line_r.right - line_r.left) as f32, (line_r.bottom - line_r.top) as f32, c.px(6) as f32, bg);
                    }
                }
                c.draw_text(txt, line_r, c.px(fs), wt, if is_active { pal.fg } else { pal.muted }, LEFT_VCENTER);
                if can_seek { hits.push(HitRegion { rect: line_r, action: HitAction::LyricsSeek(lines[idx].at_ms) }); }
            }
            if show_resume {
                let bw = c.px(124).min(c.w - pad * 2);
                let btn = rect(c.w - pad - bw, c.h - pad - resume_h, c.w - pad, c.h - pad);
                let rv = vis(hits.len());
                let bg = if rv.pressed { tokens::argb(pal.accent, 195) }
                    else { tokens::argb(pal.accent, 224u8.saturating_add((rv.hover_t * 31.0).round() as u8)) };
                c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(8) as f32, bg);
                c.draw_text(t!("К текущей строке", "To current line", tw: "回到目前歌詞"), btn, c.px(10), 600, pal.on_accent, CENTER_VCENTER);
                hits.push(HitRegion { rect: btn, action: HitAction::LyricsResumeAuto });
            }
        }
        LyricsStatus::Found { data: LyricsData::Plain(lines), .. } if !lines.is_empty() => {
            let line_h = c.px(LINE_H_PLAIN).max(18);
            let visible = (body_h / line_h).max(1) as usize;
            let (start, end) = lyrics_window(lines.len(), None, visible, scroll_offset);
            for (row, line) in lines[start..end].iter().enumerate() {
                let y = top + row as i32 * line_h;
                c.draw_text(line, rect(pad, y, c.w - pad, y + line_h), c.px(12), 400, pal.fg, LEFT_VCENTER);
            }
        }
        LyricsStatus::NetworkError => {
            draw_import_button(c, pal, pad, top, body_h, t!("Ошибка сети", "Network error", tw: "網路錯誤"), &vis, &mut hits);
        }
        LyricsStatus::NotFound | LyricsStatus::Found { .. } => {
            draw_import_button(c, pal, pad, top, body_h, t!("Текст не найден", "Lyrics not found", tw: "找不到歌詞"), &vis, &mut hits);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING_LRC: &str = "[00:01.00]Метка 1\n[00:10.00]Метка 2\n[00:41.00]Метка 3\n[00:43.00]Метка 4\n[01:00.00]Метка 5\n";

    #[test]
    fn c03_before_first_timestamp_never_highlights_any_line() {
        let Some(LyricsData::Synced(lines)) = lyrics::parse_lrc_or_txt(TIMING_LRC) else { panic!("synced") };
        let active = lyrics::active_line_index(&lines, 500);
        assert_eq!(active, None);
        assert_eq!(lyrics_window(lines.len(), active, 5, 0), (0, 5));
        for i in 0..lines.len() { assert_eq!(line_style(active, i), (false, 12, 400)); }
    }

    #[test]
    fn c03_timing_test_lrc_marks_and_click_to_seek_permille() {
        let Some(LyricsData::Synced(lines)) = lyrics::parse_lrc_or_txt(TIMING_LRC) else { panic!("synced") };
        assert_eq!(lyrics::active_line_index(&lines, 1_000), Some(0));
        assert_eq!(lyrics::active_line_index(&lines, 10_000), Some(1));
        let idx = lyrics::active_line_index(&lines, 41_500);
        assert_eq!(idx, Some(2));
        assert_eq!(lines[idx.unwrap()].text, "Метка 3");
        assert_eq!(line_style(idx, 2), (true, 15, 700));
        assert_eq!(line_style(idx, 1), (false, 12, 400));
        assert_eq!(seek_permille(41_000, 100_000), Some(410));
        assert_eq!(seek_permille(-500, 100_000), Some(0));
        assert_eq!(seek_permille(150_000, 100_000), Some(1000));
        assert_eq!(seek_permille(10_000, 0), None);
    }

    #[test]
    fn c04_manual_scroll_clamps_synced_and_plain_bounds() {
        assert_eq!(lyrics_window(10, Some(4), 5, 0), (2, 7));
        assert_eq!(clamp_lyrics_offset(10, Some(4), 5, 99), 3);
        assert_eq!(clamp_lyrics_offset(10, Some(4), 5, -99), -2);
        assert_eq!(lyrics_window(10, None, 5, 20), (5, 10));
        assert_eq!(clamp_lyrics_offset(5, None, 6, 3), 0);
        assert_eq!(lyrics_window(0, None, 5, 2), (0, 0));
    }

    #[test]
    fn header_subtitle_hides_raw_yandex_desktop_id() {
        let s = MediaSnapshot { title: "Track".into(), artist: "Artist".into(), app_id: "ru.yandex.desktop.music".into(), ..Default::default() };
        let sub = header_subtitle(Some(&s), LyricsSource::LocalThenLrclib);
        assert!(!sub.contains("ru.yandex"), "sub={sub}");
        assert!(sub.contains("Яндекс Музыка"), "sub={sub}");
    }
}
