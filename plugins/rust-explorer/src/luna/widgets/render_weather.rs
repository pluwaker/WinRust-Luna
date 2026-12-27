//! IslandApp OLED renderer for `Forecast`: atmospheric header, `Часы`/`Неделя` toggle, and 6 telemetry mini-tiles.
use winrust_common::{
    luna::{WidgetInstance, store::{WeatherCache, WeatherConfig, WeatherFreshness}, tokens},
    t, tf,
};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

use super::{
    super::data::weather,
    render_weather_icons::{draw_location_arrow, draw_temp_bar, draw_weather_icon},
    render_weather_tiles::render_telemetry_grid,
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
    surface_oled::{OLED_MUTED_RGB, OLED_TEXT_RGB, OLED_TILE_RGB, draw_oled_card_bg},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn condition_glow(code: u16) -> u32 {
    match code {
        0 => 0xFFB547,
        1..=3 => 0x5E8CB8,
        45 | 48 => 0x7A8FA6,
        51..=67 | 80..=82 => 0x3A8DFF,
        71..=77 | 85 | 86 => 0x8ED6FF,
        95..=99 => 0x8B5CF6,
        _ => 0x4A78A8,
    }
}

pub(crate) fn render_forecast(c: &Canvas, pal: &Palette, w: &WidgetInstance, tab: u8, vis: impl Fn(usize) -> HitVisual) -> Vec<HitRegion> {
    let (cfg_opt, cache_opt, freshness, _err) = weather::snapshot();
    render_forecast_with_tab(c, pal, w, cfg_opt.as_ref(), cache_opt.as_ref(), freshness, tab, vis)
}

#[cfg(test)]
pub(crate) fn render_forecast_with(
    c: &Canvas, pal: &Palette, w: &WidgetInstance,
    cfg_opt: Option<&WeatherConfig>, cache_opt: Option<&WeatherCache>,
    freshness: WeatherFreshness, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    render_forecast_with_tab(c, pal, w, cfg_opt, cache_opt, freshness, 0, vis)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_forecast_with_tab(
    c: &Canvas, pal: &Palette, w: &WidgetInstance,
    cfg_opt: Option<&WeatherConfig>, cache_opt: Option<&WeatherCache>,
    freshness: WeatherFreshness, tab: u8, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    let glow = cache_opt.map_or(0x4A78A8, |cc| condition_glow(cc.code));
    draw_oled_card_bg(c, pal, Some(glow), (0.82, 0.14), 78, 0.0);
    let mut hits = Vec::new();
    let pad = c.px(if w.w == 1 && w.h == 1 { 12 } else { 14 });

    if freshness == WeatherFreshness::Unconfigured || cfg_opt.is_none() {
        c.draw_text(t!("Погода", "Weather", tw: "天氣"), rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(14), 600, OLED_MUTED_RGB, CENTER_VCENTER);
        let btn_h = c.px(32);
        let btn = rect(pad + c.px(8), c.h / 2 - btn_h / 2 + c.px(8), c.w - pad - c.px(8), c.h / 2 + btn_h / 2 + c.px(8));
        let bv = vis(0);
        let a = if bv.pressed { 195 } else { 228u8.saturating_add((bv.hover_t * 27.0).round() as u8) };
        c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, tokens::argb(pal.accent, a));
        c.draw_text(t!("Настроить погоду", "Set up weather", tw: "設定天氣"), btn, c.px(12), 600, pal.on_accent, CENTER_VCENTER);
        hits.push(HitRegion { rect: btn, action: HitAction::WeatherSetup });
        return hits;
    }

    let cfg = cfg_opt.unwrap();
    let Some(cache) = cache_opt.filter(|_| freshness != WeatherFreshness::Expired) else {
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad, pad + c.px(24)), c.px(15), 600, OLED_TEXT_RGB, CENTER_VCENTER);
        c.draw_text(t!("Нет свежих данных", "No fresh data", tw: "沒有最新資料"), rect(pad, c.h / 2 - c.px(16), c.w - pad, c.h / 2 + c.px(4)), c.px(12), 400, OLED_MUTED_RGB, CENTER_VCENTER);
        let btn = rect(pad + c.px(16), c.h / 2 + c.px(10), c.w - pad - c.px(16), c.h / 2 + c.px(40));
        let bv = vis(0);
        c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, tokens::argb(0xFFFFFF, 26u8.saturating_add((bv.hover_t * 32.0).round() as u8)));
        c.draw_text(t!("Повторить", "Retry", tw: "重試"), btn, c.px(12), 600, OLED_TEXT_RGB, CENTER_VCENTER);
        hits.push(HitRegion { rect: btn, action: HitAction::WeatherRetry });
        return hits;
    };

    let temp_s = format!("{:.0}\u{00B0}", cache.temp_c);
    let cond_s = weather::weather_label(cache.code);
    if w.w == 1 && w.h == 1 {
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad - c.px(22), pad + c.px(18)), c.px(12), 600, OLED_TEXT_RGB, LEFT_VCENTER);
        draw_weather_icon(c, (c.w - pad - c.px(10)) as f32, (pad + c.px(10)) as f32, c.px(20) as f32, cache.code);
        c.draw_text(&temp_s, rect(pad, c.h / 2 - c.px(24), c.w - pad, c.h / 2 + c.px(22)), c.px(38), 600, OLED_TEXT_RGB, LEFT_VCENTER);
        c.draw_text(cond_s, rect(pad, c.h - pad - c.px(18), c.w - pad, c.h - pad), c.px(12), 400, OLED_MUTED_RGB, LEFT_VCENTER);
        return hits;
    }

    // Header: city + temp on left, condition icon + hi/lo + tab toggle on right.
    let city_w = c.measure_text_width(&cfg.city, c.px(14), 600).min(c.w / 2 - pad);
    c.draw_text(&cfg.city, rect(pad, pad, pad + city_w + c.px(4), pad + c.px(18)), c.px(14), 700, OLED_TEXT_RGB, LEFT_VCENTER);
    draw_location_arrow(c, (pad + city_w + c.px(5)) as f32, (pad + c.px(4)) as f32, c.px(9) as f32, tokens::argb(OLED_TEXT_RGB, 215));
    c.draw_text(&temp_s, rect(pad, pad + c.px(17), pad + c.px(96), pad + c.px(56)), c.px(38), 600, OLED_TEXT_RGB, LEFT_VCENTER);
    draw_weather_icon(c, (c.w - pad - c.px(16)) as f32, (pad + c.px(16)) as f32, c.px(26) as f32, cache.code);
    c.draw_text(cond_s, rect(c.w / 2, pad + c.px(28), c.w - pad, pad + c.px(43)), c.px(11), 600, OLED_TEXT_RGB, RIGHT_VCENTER);
    let hilo = tf!("Н:{:.0}° В:{:.0}°", "L:{:.0}° H:{:.0}°", tw: "低:{:.0}° 高:{:.0}°", cache.min_c, cache.max_c);
    c.draw_text(&hilo, rect(c.w / 2, pad + c.px(43), c.w - pad, pad + c.px(56)), c.px(10), 400, OLED_MUTED_RGB, RIGHT_VCENTER);
    if freshness == WeatherFreshness::Stale {
        c.draw_text(t!("Устарело", "Stale", tw: "已過期"), rect(pad + c.px(88), pad + c.px(38), c.w / 2, pad + c.px(54)), c.px(9), 600, pal.accent, LEFT_VCENTER);
    }

    if w.h < 2 { return hits; }

    // `Часы` / `Неделя` segmented pill toggle.
    let seg_y = pad + c.px(62);
    let seg_h = c.px(22);
    let seg_r = rect(pad, seg_y, c.w - pad, seg_y + seg_h);
    c.fill_round_rect(seg_r.left as f32, seg_r.top as f32, (seg_r.right - seg_r.left) as f32, seg_h as f32, c.px(8) as f32, tokens::argb(OLED_TILE_RGB, 235));
    let half_w = (seg_r.right - seg_r.left) / 2;
    for (ti, lbl) in [t!("Часы", "Hourly", tw: "逐時"), t!("Неделя", "Week", tw: "一週")].into_iter().enumerate() {
        let tr = rect(seg_r.left + ti as i32 * half_w + 2, seg_y + 2, seg_r.left + (ti as i32 + 1) * half_w - 2, seg_y + seg_h - 2);
        if tab as usize == ti {
            c.fill_round_rect(tr.left as f32, tr.top as f32, (tr.right - tr.left) as f32, (tr.bottom - tr.top) as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, 34));
        }
        c.draw_text(lbl, tr, c.px(10), if tab as usize == ti { 700 } else { 500 }, if tab as usize == ti { OLED_TEXT_RGB } else { OLED_MUTED_RGB }, CENTER_VCENTER);
        hits.push(HitRegion { rect: tr, action: HitAction::WeatherTab(ti as u8) });
    }

    let forecast_top = seg_y + seg_h + c.px(8);
    let forecast_h = c.px(86);
    if tab == 0 && !cache.hourly.is_empty() {
        let labels = weather::format_hourly_labels(&cache.hourly);
        let count = cache.hourly.len().min(6);
        let cw = (c.w - pad * 2).max(1) as f32 / count as f32;
        for (i, hp) in cache.hourly.iter().take(count).enumerate() {
            let x0 = pad + (i as f32 * cw).round() as i32;
            let x1 = pad + ((i + 1) as f32 * cw).round() as i32;
            c.draw_text(&labels[i], rect(x0, forecast_top + c.px(6), x1, forecast_top + c.px(22)), c.px(10), if i == 0 { 700 } else { 400 }, if i == 0 { OLED_TEXT_RGB } else { OLED_MUTED_RGB }, CENTER_VCENTER);
            draw_weather_icon(c, (x0 + x1) as f32 * 0.5, (forecast_top + c.px(42)) as f32, c.px(19) as f32, hp.code);
            c.draw_text(&format!("{:.0}\u{00B0}", hp.temp_c), rect(x0, forecast_top + c.px(60), x1, forecast_top + c.px(78)), c.px(12), 700, OLED_TEXT_RGB, CENTER_VCENTER);
        }
    } else if !cache.daily.is_empty() {
        let days = cache.daily.len().min(7);
        let all_min = cache.daily[..days].iter().fold(f32::INFINITY, |m, d| m.min(d.min_c));
        let all_max = cache.daily[..days].iter().fold(f32::NEG_INFINITY, |m, d| m.max(d.max_c));
        let row_h = (forecast_h / days as i32).clamp(c.px(12), c.px(18));
        for (i, dp) in cache.daily.iter().take(days).enumerate() {
            let y0 = forecast_top + i as i32 * row_h;
            let lbl = weather::format_daily_label(i, &dp.day_label);
            c.draw_text(&lbl, rect(pad, y0, pad + c.px(54), y0 + row_h), c.px(10), if i == 0 { 700 } else { 400 }, OLED_TEXT_RGB, LEFT_VCENTER);
            draw_weather_icon(c, (pad + c.px(66)) as f32, (y0 + row_h / 2) as f32, c.px(13) as f32, dp.code);
            c.draw_text(&format!("{:.0}\u{00B0}", dp.min_c), rect(pad + c.px(80), y0, pad + c.px(108), y0 + row_h), c.px(10), 400, OLED_MUTED_RGB, RIGHT_VCENTER);
            draw_temp_bar(c, pad + c.px(114), y0 + row_h / 2, (c.w - pad * 2 - c.px(148)).max(c.px(24)), dp.min_c, dp.max_c, all_min, all_max);
            c.draw_text(&format!("{:.0}\u{00B0}", dp.max_c), rect(c.w - pad - c.px(28), y0, c.w - pad, y0 + row_h), c.px(10), 700, OLED_TEXT_RGB, RIGHT_VCENTER);
        }
    }

    let grid_top = forecast_top + forecast_h + c.px(6);
    if c.h - pad - grid_top >= c.px(90) {
        render_telemetry_grid(c, rect(pad, grid_top, c.w - pad, c.h - pad), cache);
    }
    hits
}
