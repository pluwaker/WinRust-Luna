//! Renderer for the `Lyrics` Luna widget card with pre-first-line neutrality, manual scroll, and click-to-seek.
use winrust_common::{
    luna::{WidgetInstance, lyrics::{self, LyricsData, LyricsSource}, media::MediaSnapshot, tokens},
    t,
};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
use super::{
    super::data::media::LyricsStatus,
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
pub(crate) const LINE_H_SYNCED: i32 = 28;
pub(crate) const LINE_H_PLAIN: i32 = 22;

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
    let hdr_h = px_at(24, dpi);
    let top = pad + hdr_h + px_at(10, dpi);
    let body_h = (h_px - pad - top).max(24);
    let lh = px_at(if is_synced { LINE_H_SYNCED } else { LINE_H_PLAIN }, dpi).max(if is_synced { 22 } else { 18 });
    (body_h / lh).max(1) as usize
}

/// Computes seek target in `0..=1000` permille, or `None` when track duration is unknown (`<= 0`).
pub(crate) fn seek_permille(at_ms: i64, len_ms: i64) -> Option<i32> {
    if len_ms <= 0 { return None; }
    Some(((at_ms as i128 * 1000) / len_ms as i128).clamp(0, 1000) as i32)
}

/// Returns `(is_active, font_dip, font_weight)`. Never highlights when `active == None` (`C03`).
pub(crate) fn line_style(active: Option<usize>, idx: usize) -> (bool, i32, i32) {
    if active == Some(idx) { (true, 14, 700) } else { (false, 12, 400) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_lyrics(
    c: &Canvas,
    pal: &Palette,
    _w: &WidgetInstance,
    snap: Option<&MediaSnapshot>,
    pos_ms: i64,
    status: &LyricsStatus,
    source: LyricsSource,
    scroll_offset: i32,
    vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let hdr_h = c.px(24);
    let src_w = c.px(108);
    c.draw_text(t!("Текст песни", "Lyrics", tw: "歌詞"), rect(pad, pad, c.w - pad - src_w - c.px(6), pad + hdr_h), c.px(13), 600, pal.fg, LEFT_VCENTER);

    let src_r = rect(c.w - pad - src_w, pad + c.px(1), c.w - pad, pad + hdr_h - c.px(1));
    let sv = vis(hits.len());
    let src_bg = if sv.pressed { tokens::argb(pal.accent, 95) }
        else { tokens::argb(0xFFFFFF, 24u8.saturating_add((sv.hover_t * 36.0).round() as u8)) };
    c.fill_round_rect(src_r.left as f32, src_r.top as f32, (src_r.right - src_r.left) as f32, (src_r.bottom - src_r.top) as f32, c.px(8) as f32, src_bg);
    let src_lbl = match source {
        LyricsSource::LocalOnly => t!("Локальный", "Local", tw: "本機"),
        LyricsSource::LocalThenLrclib => t!("Авто (LRCLIB)", "Auto (LRCLIB)", tw: "自動 (LRCLIB)"),
    };
    c.draw_text(src_lbl, src_r, c.px(10), 500, pal.fg, CENTER_VCENTER);
    hits.push(HitRegion { rect: src_r, action: HitAction::LyricsSourceToggle });

    let top = pad + hdr_h + c.px(10);
    let body_h = (c.h - pad - top).max(24);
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
            let list_h = if show_resume { (body_h - resume_h - c.px(4)).max(22) } else { body_h };
            let line_h = c.px(LINE_H_SYNCED).max(22);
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
                if is_active {
                    c.fill_round_rect(pad as f32, (y + c.px(4)) as f32, c.px(3) as f32, (line_h - c.px(8)) as f32, 1.5, tokens::argb(pal.accent, 255));
                }
                let color = if is_active { pal.fg } else { pal.muted };
                c.draw_text(txt, rect(pad + c.px(10), y, c.w - pad, y + line_h), c.px(fs), wt, color, LEFT_VCENTER);
                if can_seek {
                    hits.push(HitRegion { rect: line_r, action: HitAction::LyricsSeek(lines[idx].at_ms) });
                }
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
            let msg_y = top + body_h / 2 - c.px(28);
            c.draw_text(t!("Ошибка сети", "Network error", tw: "網路錯誤"), rect(pad, msg_y, c.w - pad, msg_y + c.px(24)), c.px(13), 500, pal.muted, CENTER_VCENTER);
            let bw = c.px(136).min(c.w - pad * 2);
            let btn = rect(c.w / 2 - bw / 2, msg_y + c.px(30), c.w / 2 + bw / 2, msg_y + c.px(60));
            let bv = vis(hits.len());
            let fill = if bv.pressed { tokens::argb(pal.accent, 200) }
                else { tokens::argb(pal.accent, 228u8.saturating_add((bv.hover_t * 27.0).round() as u8)) };
            c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, fill);
            c.draw_text(t!("Добавить LRC…", "Add LRC…", tw: "新增 LRC…"), btn, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
            hits.push(HitRegion { rect: btn, action: HitAction::LyricsImport });
        }
        LyricsStatus::NotFound | LyricsStatus::Found { .. } => {
            let msg_y = top + body_h / 2 - c.px(28);
            c.draw_text(t!("Текст не найден", "Lyrics not found", tw: "找不到歌詞"), rect(pad, msg_y, c.w - pad, msg_y + c.px(24)), c.px(13), 500, pal.muted, CENTER_VCENTER);
            let bw = c.px(136).min(c.w - pad * 2);
            let btn = rect(c.w / 2 - bw / 2, msg_y + c.px(30), c.w / 2 + bw / 2, msg_y + c.px(60));
            let bv = vis(hits.len());
            let fill = if bv.pressed { tokens::argb(pal.accent, 200) }
                else { tokens::argb(pal.accent, 228u8.saturating_add((bv.hover_t * 27.0).round() as u8)) };
            c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, fill);
            c.draw_text(t!("Добавить LRC…", "Add LRC…", tw: "新增 LRC…"), btn, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
            hits.push(HitRegion { rect: btn, action: HitAction::LyricsImport });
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
        for i in 0..lines.len() {
            assert_eq!(line_style(active, i), (false, 12, 400));
        }
    }

    #[test]
    fn c03_timing_test_lrc_marks_and_click_to_seek_permille() {
        let Some(LyricsData::Synced(lines)) = lyrics::parse_lrc_or_txt(TIMING_LRC) else { panic!("synced") };
        assert_eq!(lyrics::active_line_index(&lines, 1_000), Some(0));
        assert_eq!(lyrics::active_line_index(&lines, 10_000), Some(1));
        let idx = lyrics::active_line_index(&lines, 41_500);
        assert_eq!(idx, Some(2));
        assert_eq!(lines[idx.unwrap()].text, "Метка 3");
        assert_eq!(line_style(idx, 2), (true, 14, 700));
        assert_eq!(line_style(idx, 1), (false, 12, 400));

        assert_eq!(seek_permille(41_000, 100_000), Some(410));
        assert_eq!(seek_permille(-500, 100_000), Some(0));
        assert_eq!(seek_permille(150_000, 100_000), Some(1000));
        assert_eq!(seek_permille(10_000, 0), None);
        assert_eq!(seek_permille(10_000, -1), None);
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
}
