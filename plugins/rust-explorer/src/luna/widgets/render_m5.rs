//! M5 widget renderers: `Cover`, `Spectrum`, `Event`, and `Devices` (`Custom` in `render_custom`).
use winrust_common::{
    luna::{
        WidgetInstance,
        audio_fft::{AudioAnalyzer, AudioStatus, NUM_BANDS, SpectrumFrame},
        media::MediaSnapshot,
        tokens,
    },
    t,
};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER},
};

use super::{
    super::data::{calendar, photo_cache::CachedPhoto},
    state::{HitAction, HitRegion},
    surface::{Canvas, Palette},
};
pub(crate) use super::render_custom::render_custom;
#[cfg(test)]
pub(crate) use super::render_custom::render_custom_template;

const L_MID: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const C_MID: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const R_MID: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

pub(crate) fn render_cover(
    c: &Canvas,
    pal: &Palette,
    _w: &WidgetInstance,
    snap: Option<&MediaSnapshot>,
    cover: Option<&CachedPhoto>,
) -> Vec<HitRegion> {
    if let Some(pic) = cover {
        c.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, tokens::WIDGET_RADIUS);
        let rim = c.px(1).max(1) as f32;
        c.stroke_round_rect(rim * 0.5, rim * 0.5, c.w as f32 - rim, c.h as f32 - rim, c.px(tokens::WIDGET_RADIUS) as f32, rim, pal.rim_argb);
    } else {
        c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
        let sz = (c.w.min(c.h) as f32 * 0.42).max(32.0);
        let (x, y) = ((c.w as f32 - sz) * 0.5, (c.h as f32 - sz) * 0.44);
        c.fill_round_rect(x, y, sz, sz, c.px(14) as f32, tokens::argb(pal.accent, 42));
        c.stroke_round_rect(x, y, sz, sz, c.px(14) as f32, 1.2, tokens::argb(pal.accent, 118));
        c.draw_text("\u{266B}", rect(x as i32, y as i32, (x + sz) as i32, (y + sz) as i32), (sz as i32 / 2).clamp(18, 42), 600, pal.accent, C_MID);
    }
    let mut hits = Vec::new();
    if let Some(s) = snap.filter(|m| !m.title.trim().is_empty()) {
        let pad = c.px(12);
        let cap_h = c.px(if c.h >= 220 { 44 } else { 32 });
        let y0 = c.h - cap_h;
        c.fill_round_rect(0.0, y0 as f32, c.w as f32, cap_h as f32, c.px(12) as f32, tokens::argb(0x0A0B10, 185));
        let title_r = rect(pad, y0 + c.px(3), c.w - pad, y0 + cap_h / 2 + c.px(2));
        c.draw_text(&s.title, title_r, c.px(11), 600, pal.fg, L_MID);
        if !s.artist.trim().is_empty() {
            c.draw_text(&s.artist, rect(pad, y0 + cap_h / 2, c.w - pad, c.h - c.px(4)), c.px(9), 400, pal.muted, L_MID);
        }
        hits.push(HitRegion { rect: rect(0, 0, c.w, c.h), action: HitAction::MediaPlayPause });
    }
    hits
}

pub(crate) fn render_spectrum(c: &Canvas, pal: &Palette, inst: &WidgetInstance) {
    let frame = AudioAnalyzer::snapshot();
    render_spectrum_frame(c, pal, inst, &frame);
}

pub(crate) fn render_spectrum_frame(
    c: &Canvas,
    pal: &Palette,
    _inst: &WidgetInstance,
    frame: &SpectrumFrame,
) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let pad = c.px(14);
    let live = !frame.is_silent && frame.status == AudioStatus::Running;
    c.draw_text(
        t!("Спектр", "Spectrum", tw: "頻譜"),
        rect(pad, c.px(10), c.w - pad - c.px(52), c.px(28)),
        c.px(11),
        600,
        pal.fg,
        L_MID,
    );
    let status_lbl = if live {
        t!("В эфире", "Live", tw: "即時")
    } else {
        t!("Тихо", "Idle", tw: "靜音")
    };
    c.draw_text(
        status_lbl,
        rect(c.w - pad - c.px(56), c.px(10), c.w - pad, c.px(28)),
        c.px(9),
        500,
        if live { pal.accent } else { pal.muted },
        R_MID,
    );

    let bar_count = if c.w < 200 { 16 } else { NUM_BANDS };
    let top_y = c.px(36);
    let bot_y = c.h - c.px(16);
    let span_w = (c.w - pad * 2).max(24) as f32;
    let max_h = (bot_y - top_y).max(16) as f32;
    let slot_w = span_w / bar_count as f32;
    let bw = (slot_w * 0.64).max(2.0);
    for i in 0..bar_count {
        let bi = (i * NUM_BANDS) / bar_count;
        let v = if live { frame.bands[bi].clamp(0.06, 1.0) } else { 0.08 + ((i % 4) as f32) * 0.03 };
        let bh = (v * max_h).max(4.0);
        let x = pad as f32 + i as f32 * slot_w + (slot_w - bw) * 0.5;
        let alpha = if live { 225 } else { 78 };
        c.fill_round_rect(x, bot_y as f32 - bh, bw, bh, bw * 0.45, tokens::argb(pal.accent, alpha));
    }
}

pub(crate) fn render_event(c: &Canvas, pal: &Palette, inst: &WidgetInstance) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let pad = c.px(14);
    let title = if inst.title.trim().is_empty() { t!("Событие", "Event", tw: "活動") } else { inst.title.trim() };
    c.draw_text(title, rect(pad, c.px(12), c.w - pad, c.px(32)), c.px(11), 600, pal.muted, L_MID);
    let days_txt = parse_event_days(&inst.content_id)
        .map(|d| if d >= 0 { format!("{d}d") } else { format!("+{}d", d.abs()) })
        .unwrap_or_else(|| "—".into());
    c.draw_text(&days_txt, rect(pad, c.px(34), c.w - pad, c.h - c.px(30)), c.px(32), 700, pal.accent, L_MID);
    let sub = if inst.content_id.trim().is_empty() {
        t!("Укажите дату (ГГГГ-ММ-ДД)", "Set date (YYYY-MM-DD)", tw: "設定日期 (YYYY-MM-DD)")
    } else {
        inst.content_id.trim()
    };
    c.draw_text(sub, rect(pad, c.h - c.px(28), c.w - pad, c.h - c.px(10)), c.px(10), 400, pal.muted, L_MID);
}

fn parse_event_days(raw: &str) -> Option<i64> {
    let mut parts = raw.trim().split('-');
    let (y, m, d) = (parts.next()?.parse::<i32>().ok()?, parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?);
    let (ty, tm, td) = calendar::today_ymd();
    let jdn = |yy: i32, mm: i32, dd: i32| -> i64 {
        let a = (14 - mm) / 12;
        let y1 = yy as i64 + 4800 - a as i64;
        let m1 = mm as i64 + 12 * a as i64 - 3;
        dd as i64 + (153 * m1 + 2) / 5 + 365 * y1 + y1 / 4 - y1 / 100 + y1 / 400 - 32045
    };
    Some(jdn(y, m as i32, d as i32) - jdn(ty, tm as i32, td as i32))
}

#[repr(C)]
struct SysPowerStatus { ac_line: u8, battery_flag: u8, life_pct: u8, system_flag: u8, life_time: u32, full_life_time: u32 }
#[link(name = "kernel32")]
unsafe extern "system" { fn GetSystemPowerStatus(lp: *mut SysPowerStatus) -> i32; }

pub(crate) fn render_devices(c: &Canvas, pal: &Palette, _inst: &WidgetInstance) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let pad = c.px(14);
    c.draw_text(t!("Устройства", "Devices", tw: "裝置"), rect(pad, c.px(12), c.w - pad, c.px(32)), c.px(11), 600, pal.muted, L_MID);
    let mut s = SysPowerStatus { ac_line: 255, battery_flag: 255, life_pct: 255, system_flag: 0, life_time: 0, full_life_time: 0 };
    let ok = unsafe { GetSystemPowerStatus(&mut s) != 0 };
    let has_batt = ok && s.battery_flag != 128 && s.life_pct <= 100;
    let pct_str = if has_batt { format!("{}%", s.life_pct) } else { "—".into() };
    let status = if !has_batt {
        t!("Питание от сети / нет АКБ", "AC / No battery", tw: "交流電 / 無電池")
    } else if s.ac_line == 1 {
        t!("Зарядка", "Charging", tw: "充電中")
    } else {
        t!("От батареи", "On battery", tw: "使用電池")
    };
    c.draw_text(&pct_str, rect(pad, c.px(34), c.w - pad, c.h - c.px(38)), c.px(30), 700, if has_batt { pal.fg } else { pal.muted }, L_MID);
    let bar_y = c.h - c.px(34);
    let bw = (c.w - pad * 2).max(20) as f32;
    c.fill_round_rect(pad as f32, bar_y as f32, bw, c.px(6) as f32, 3.0, tokens::argb(0xFFFFFF, 28));
    if has_batt {
        let col = if s.life_pct <= 20 && s.ac_line != 1 { pal.danger } else { pal.accent };
        c.fill_round_rect(pad as f32, bar_y as f32, (bw * s.life_pct as f32 / 100.0).max(6.0), c.px(6) as f32, 3.0, tokens::argb(col, 240));
    }
    c.draw_text(status, rect(pad, c.h - c.px(24), c.w - pad, c.h - c.px(8)), c.px(10), 400, pal.muted, L_MID);
}
