//! Renderers for `Month`, `Forecast`, `Clock`, `AnalogClock`, `Lyrics`, `NowPlaying`, and `RecordPlayer`.
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::{
    luna::{WidgetInstance, store::WeatherFreshness, tokens},
    t,
};
use windows_sys::Win32::{
    Foundation::{RECT, SYSTEMTIME},
    Globalization::GetDateFormatW,
    Graphics::Gdi::*,
    System::SystemInformation::GetLocalTime,
};

use super::{
    super::data::{calendar, weather},
    state::{CalendarState, HitAction, HitRegion},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const DATE_SHORTDATE: u32 = 1;
const LOCALE_USER_DEFAULT: u32 = 0x0400;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn local_time() -> SYSTEMTIME {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    st
}

fn short_date(st: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 48];
    let n = unsafe { GetDateFormatW(LOCALE_USER_DEFAULT, DATE_SHORTDATE, st, std::ptr::null(), buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())])
    } else {
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
    }
}

pub(crate) fn render_month(c: &Canvas, pal: &Palette, w: &WidgetInstance, cal: &CalendarState) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let today = cal.last_today;
    let (vy, vm) = cal.viewed;
    let grid = calendar::month_grid(vy, vm, cal.monday_first);

    // S (1x1): big current date.
    if w.w == 1 && w.h == 1 {
        c.draw_text(calendar::month_name(today.1), rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(12), 600, pal.today, CENTER_VCENTER);
        c.draw_text(&today.2.to_string(), rect(pad, pad + c.px(20), c.w - pad, c.h - pad), c.px(48), 600, pal.fg, CENTER_VCENTER);
        return hits;
    }

    let hdr_h = c.px(26);
    let nav_w = c.px(24);
    let prev_r = rect(pad, pad, pad + nav_w, pad + hdr_h);
    let next_r = rect(c.w - pad - nav_w, pad, c.w - pad, pad + hdr_h);
    let title_r = rect(prev_r.right + c.px(4), pad, next_r.left - c.px(4), pad + hdr_h);
    let title = format!("{} {}", calendar::month_name(vm), vy);
    c.draw_text("\u{2039}", prev_r, c.px(18), 500, pal.muted, CENTER_VCENTER);
    c.draw_text(&title, title_r, c.px(14), 600, pal.fg, CENTER_VCENTER);
    c.draw_text("\u{203A}", next_r, c.px(18), 500, pal.muted, CENTER_VCENTER);
    hits.push(HitRegion { rect: prev_r, action: HitAction::CalPrev });
    hits.push(HitRegion { rect: next_r, action: HitAction::CalNext });
    hits.push(HitRegion { rect: title_r, action: HitAction::CalHome });

    let dow_y = pad + hdr_h + c.px(4);
    let dow_h = c.px(20);
    let grid_w = (c.w - pad * 2).max(7);
    let col_w = grid_w as f32 / 7.0;
    for i in 0..7 {
        let x0 = pad + (i as f32 * col_w).round() as i32;
        let x1 = pad + ((i + 1) as f32 * col_w).round() as i32;
        c.draw_text(calendar::weekday_short(i, cal.monday_first), rect(x0, dow_y, x1, dow_y + dow_h), c.px(11), 500, pal.muted, CENTER_VCENTER);
    }

    // M (2x1): current week strip. L (2x2): full 4–6 row month grid.
    let rows: Vec<[calendar::DayCell; 7]> = if w.h == 1 {
        let t_grid = calendar::month_grid(today.0, today.1, cal.monday_first);
        calendar::week_row(&t_grid, today.0, today.1, today.2).into_iter().collect()
    } else {
        grid.rows
    };
    let body_y = dow_y + dow_h + c.px(2);
    let body_h = (c.h - pad - body_y).max(1);
    let row_h = body_h as f32 / rows.len().max(1) as f32;
    for (ri, row) in rows.iter().enumerate() {
        let y0 = body_y + (ri as f32 * row_h).round() as i32;
        let y1 = body_y + ((ri + 1) as f32 * row_h).round() as i32;
        for (ci, cell) in row.iter().enumerate() {
            let x0 = pad + (ci as f32 * col_w).round() as i32;
            let x1 = pad + ((ci + 1) as f32 * col_w).round() as i32;
            let is_today = cell.year == today.0 && cell.month == today.1 && cell.day == today.2;
            if is_today {
                let rad = ((x1 - x0).min(y1 - y0) as f32 * 0.42).max(9.0);
                c.fill_circle((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5, rad, tokens::argb(pal.today, 255));
            }
            let color = if is_today { 0xFFFFFF } else if cell.in_month { pal.fg } else { pal.muted };
            let weight = if is_today { 700 } else { 400 };
            c.draw_text(&cell.day.to_string(), rect(x0, y0, x1, y1), c.px(12), weight, color, CENTER_VCENTER);
        }
    }
    hits
}

pub(crate) fn render_forecast(c: &Canvas, pal: &Palette, w: &WidgetInstance) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let (cfg_opt, cache_opt, freshness, _err) = weather::snapshot();

    if freshness == WeatherFreshness::Unconfigured || cfg_opt.is_none() {
        c.draw_text(t!("Погода", "Weather", tw: "天氣"), rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(13), 600, pal.muted, CENTER_VCENTER);
        let btn_h = c.px(30);
        let btn = rect(pad + c.px(8), c.h / 2 - btn_h / 2 + c.px(8), c.w - pad - c.px(8), c.h / 2 + btn_h / 2 + c.px(8));
        c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, tokens::argb(pal.accent, 235));
        c.draw_text(t!("Настроить погоду", "Set up weather", tw: "設定天氣"), btn, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
        hits.push(HitRegion { rect: btn, action: HitAction::WeatherSetup });
        return hits;
    }

    let cfg = cfg_opt.unwrap();
    let Some(cache) = cache_opt.filter(|_| freshness != WeatherFreshness::Expired) else {
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad, pad + c.px(24)), c.px(14), 600, pal.fg, CENTER_VCENTER);
        c.draw_text(t!("Нет свежих данных", "No fresh data", tw: "沒有最新資料"), rect(pad, c.h / 2 - c.px(16), c.w - pad, c.h / 2 + c.px(4)), c.px(11), 400, pal.muted, CENTER_VCENTER);
        let btn = rect(pad + c.px(16), c.h / 2 + c.px(10), c.w - pad - c.px(16), c.h / 2 + c.px(38));
        c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, pal.tile_argb);
        c.draw_text(t!("Повторить", "Retry", tw: "重試"), btn, c.px(11), 600, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: btn, action: HitAction::WeatherRetry });
        return hits;
    };

    let temp_s = format!("{:.0}\u{00B0}", cache.temp_c);
    let cond_s = weather::weather_label(cache.code);
    if w.w == 1 && w.h == 1 {
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad, pad + c.px(20)), c.px(11), 500, pal.muted, LEFT_VCENTER);
        c.draw_text(&temp_s, rect(pad, c.h / 2 - c.px(24), c.w - pad, c.h / 2 + c.px(22)), c.px(38), 600, pal.fg, LEFT_VCENTER);
        c.draw_text(cond_s, rect(pad, c.h - pad - c.px(20), c.w - pad, c.h - pad), c.px(11), 400, pal.muted, LEFT_VCENTER);
        return hits;
    }

    c.draw_text(&cfg.city, rect(pad, pad, c.w - pad - c.px(64), pad + c.px(22)), c.px(14), 600, pal.fg, LEFT_VCENTER);
    if freshness == WeatherFreshness::Stale {
        c.draw_text(t!("Устарело", "Stale", tw: "已過期"), rect(c.w - pad - c.px(68), pad, c.w - pad, pad + c.px(22)), c.px(10), 500, pal.accent, RIGHT_VCENTER);
    }
    let hero_y = pad + c.px(24);
    c.draw_text(&temp_s, rect(pad, hero_y, pad + c.px(96), hero_y + c.px(48)), c.px(40), 600, pal.fg, LEFT_VCENTER);
    let hilo = format!("{:.0}\u{00B0} / {:.0}\u{00B0}", cache.max_c, cache.min_c);
    c.draw_text(cond_s, rect(c.w / 2, hero_y + c.px(4), c.w - pad, hero_y + c.px(24)), c.px(13), 500, pal.fg, RIGHT_VCENTER);
    c.draw_text(&hilo, rect(c.w / 2, hero_y + c.px(24), c.w - pad, hero_y + c.px(44)), c.px(12), 400, pal.muted, RIGHT_VCENTER);

    // L (2x2): show hourly strip first when tall enough, drop hourly first when compact.
    if w.h >= 2 && c.h >= c.px(220) {
        let hy = hero_y + c.px(62);
        let hw = (c.w - pad * 2).max(1) / 5;
        for (i, hp) in cache.hourly.iter().take(5).enumerate() {
            let x0 = pad + i as i32 * hw;
            c.draw_text(&hp.hour_label, rect(x0, hy, x0 + hw, hy + c.px(18)), c.px(10), 400, pal.muted, CENTER_VCENTER);
            c.draw_text(&format!("{:.0}\u{00B0}", hp.temp_c), rect(x0, hy + c.px(20), x0 + hw, hy + c.px(40)), c.px(12), 600, pal.fg, CENTER_VCENTER);
        }
        let mut dy = hy + c.px(56);
        let row_h = c.px(26);
        for dp in cache.daily.iter().take(4) {
            if dy + row_h > c.h - pad { break; }
            c.draw_text(&dp.day_label, rect(pad, dy, pad + c.px(68), dy + row_h), c.px(12), 400, pal.muted, LEFT_VCENTER);
            c.draw_text(weather::weather_label(dp.code), rect(pad + c.px(70), dy, c.w - pad - c.px(84), dy + row_h), c.px(11), 400, pal.fg, CENTER_VCENTER);
            c.draw_text(&format!("{:.0}\u{00B0} / {:.0}\u{00B0}", dp.min_c, dp.max_c), rect(c.w - pad - c.px(82), dy, c.w - pad, dy + row_h), c.px(12), 500, pal.fg, RIGHT_VCENTER);
            dy += row_h + c.px(2);
        }
    }
    hits
}

pub(crate) fn render_clock(c: &Canvas, pal: &Palette) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let st = local_time();
    let tm = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let dt = short_date(&st);
    let pad = c.px(12);
    c.draw_text(&tm, rect(pad, c.h / 2 - c.px(32), c.w - pad, c.h / 2 + c.px(14)), c.px(42).min(c.h / 3), 600, pal.fg, CENTER_VCENTER);
    c.draw_text(&dt, rect(pad, c.h / 2 + c.px(14), c.w - pad, c.h / 2 + c.px(34)), c.px(12), 400, pal.muted, CENTER_VCENTER);
}

pub(crate) fn render_analog_clock(c: &Canvas, pal: &Palette) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let st = local_time();
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let r = (c.w.min(c.h) as f32 * 0.40).max(20.0);
    c.stroke_arc(cx, cy, r, c.px(2).max(1) as f32, 0.0, 360.0, tokens::argb(0xFFFFFF, 44));
    for i in 0..12 {
        let ang = (i as f32 * 30.0 - 90.0).to_radians();
        let inner = r * if i % 3 == 0 { 0.80 } else { 0.88 };
        let outer = r * 0.96;
        c.draw_line(cx + inner * ang.cos(), cy + inner * ang.sin(), cx + outer * ang.cos(), cy + outer * ang.sin(), if i % 3 == 0 { 2.0 } else { 1.0 }, tokens::argb(pal.muted, 180));
    }
    let min_f = st.wMinute as f32 + st.wSecond as f32 / 60.0;
    let hr_ang = ((st.wHour % 12) as f32 * 30.0 + min_f * 0.5 - 90.0).to_radians();
    let min_ang = (min_f * 6.0 - 90.0).to_radians();
    c.draw_line(cx, cy, cx + r * 0.50 * hr_ang.cos(), cy + r * 0.50 * hr_ang.sin(), c.px(3).max(2) as f32, tokens::argb(pal.fg, 255));
    c.draw_line(cx, cy, cx + r * 0.74 * min_ang.cos(), cy + r * 0.74 * min_ang.sin(), c.px(2).max(2) as f32, tokens::argb(pal.fg, 235));
    c.fill_circle(cx, cy, c.px(4).max(3) as f32, tokens::argb(pal.accent, 255));
}

pub(crate) fn render_media_idle(c: &Canvas, pal: &Palette, w: &WidgetInstance) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let pad = c.px(16);
    if matches!(w.kind, winrust_common::luna::WidgetKind::RecordPlayer) {
        let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.45);
        let r = (c.w.min(c.h) as f32 * 0.34).max(24.0);
        c.fill_circle(cx, cy, r, tokens::argb(0x101014, 255));
        for frac in [0.96_f32, 0.80, 0.64, 0.48] {
            c.stroke_arc(cx, cy, r * frac, 1.0, 0.0, 360.0, tokens::argb(0xFFFFFF, 26));
        }
        c.fill_circle(cx, cy, r * 0.30, tokens::argb(pal.accent, 230));
        c.fill_circle(cx, cy, r * 0.07, tokens::argb(pal.on_accent, 255));
        c.draw_text(t!("Ожидание источника · M4", "Waiting for source · M4", tw: "等待來源 · M4"), rect(pad, c.h - pad - c.px(24), c.w - pad, c.h - pad), c.px(11), 400, pal.muted, CENTER_VCENTER);
        return;
    }
    let title = match w.kind {
        winrust_common::luna::WidgetKind::Lyrics => t!("Текст песни", "Lyrics", tw: "歌詞"),
        _ => t!("Сейчас играет", "Now playing", tw: "現正播放"),
    };
    c.draw_text(title, rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(13), 600, pal.fg, LEFT_VCENTER);
    c.draw_text(t!("Ожидание источника · M4", "Waiting for source · M4", tw: "等待來源 · M4"), rect(pad, c.h / 2 - c.px(4), c.w - pad, c.h / 2 + c.px(24)), c.px(12), 400, pal.muted, LEFT_VCENTER);
}
