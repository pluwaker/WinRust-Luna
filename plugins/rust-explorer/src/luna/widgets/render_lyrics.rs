//! Renderer for the `Lyrics` Luna widget card with synced lines, missing-lyrics import, and source toggle.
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

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

pub(crate) fn render_lyrics(
    c: &Canvas,
    pal: &Palette,
    _w: &WidgetInstance,
    _snap: Option<&MediaSnapshot>,
    pos_ms: i64,
    status: &LyricsStatus,
    source: LyricsSource,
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
        LyricsStatus::Loading => {
            c.draw_text(t!("Поиск текста…", "Searching lyrics…", tw: "搜尋歌詞中…"), rect(pad, top, c.w - pad, top + body_h), c.px(12), 400, pal.muted, CENTER_VCENTER);
        }
        LyricsStatus::Found { data: LyricsData::Synced(lines), .. } if !lines.is_empty() => {
            let active = lyrics::active_line_index(lines, pos_ms).unwrap_or(0);
            let line_h = c.px(28).max(22);
            let mid_y = top + body_h / 2 - line_h / 2;
            for delta in -2i32..=2 {
                let idx_i = active as i32 + delta;
                if idx_i < 0 || idx_i >= lines.len() as i32 { continue; }
                let y = mid_y + delta * line_h;
                if y + line_h < top || y > c.h - pad { continue; }
                let txt = if lines[idx_i as usize].text.is_empty() { "\u{266A}" } else { lines[idx_i as usize].text.as_str() };
                if delta == 0 {
                    c.fill_round_rect(pad as f32, (y + c.px(4)) as f32, c.px(3) as f32, (line_h - c.px(8)) as f32, 1.5, tokens::argb(pal.accent, 255));
                    c.draw_text(txt, rect(pad + c.px(10), y, c.w - pad, y + line_h), c.px(14), 700, pal.fg, LEFT_VCENTER);
                } else {
                    c.draw_text(txt, rect(pad + c.px(10), y, c.w - pad, y + line_h), c.px(12), 400, pal.muted, LEFT_VCENTER);
                }
            }
        }
        LyricsStatus::Found { data: LyricsData::Plain(lines), .. } if !lines.is_empty() => {
            let mut y = top;
            let line_h = c.px(22);
            for line in lines {
                if y + line_h > c.h - pad { break; }
                c.draw_text(line, rect(pad, y, c.w - pad, y + line_h), c.px(12), 400, pal.fg, LEFT_VCENTER);
                y += line_h;
            }
        }
        _ => {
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
