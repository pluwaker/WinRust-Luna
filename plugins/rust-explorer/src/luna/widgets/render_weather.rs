//! Renderer for the `Forecast` weather card: blue-gray glass, vector icons, 6-hour row, and shared 5-day range bars.
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::{
    luna::{WidgetInstance, store::{WeatherCache, WeatherConfig, WeatherFreshness}, tokens},
    t, tf,
};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    super::data::weather,
    render_weather_icons::{draw_location_arrow, draw_temp_bar, draw_weather_icon, fill_round_rect_grad},
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const GLASS_TOP_RGB: u32 = 0x445669;
const GLASS_BOT_RGB: u32 = 0x64768B;
const SUB_TEXT_RGB: u32 = 0xD7DCE5;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn draw_weather_bg(c: &Canvas, pal: &Palette) {
    let stroke = c.px(1).max(1) as f32;
    let rad = c.px(tokens::WIDGET_RADIUS) as f32;
    let (rw, rh) = ((c.w as f32 - stroke).max(1.0), (c.h as f32 - stroke).max(1.0));
    if super::surface::is_high_contrast() {
        c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
        return;
    }
    unsafe {
        fill_round_rect_grad(
            c, 0.5 * stroke, 0.5 * stroke, rw, rh, rad,
            PointF { X: 0.0, Y: 0.0 }, PointF { X: 0.0, Y: c.h as f32 },
            tokens::argb(GLASS_TOP_RGB, 238), tokens::argb(GLASS_BOT_RGB, 230),
        );
    }
    // Subtle dark scrim so white/light-gray text comfortably exceeds 4.5:1 across the glass.
    c.fill_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, tokens::argb(0x101822, 68));
    c.stroke_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, stroke, pal.rim_argb);
}

pub(crate) fn render_forecast(c: &Canvas, pal: &Palette, w: &WidgetInstance, vis: impl Fn(usize) -> HitVisual) -> Vec<HitRegion> {
    let (cfg_opt, cache_opt, freshness, _err) = weather::snapshot();
    render_forecast_with(c, pal, w, cfg_opt.as_ref(), cache_opt.as_ref(), freshness, vis)
}

pub(crate) fn render_forecast_with(
    c: &Canvas, pal: &Palette, w: &WidgetInstance,
    cfg_opt: Option<&WeatherConfig>, cache_opt: Option<&WeatherCache>,
    freshness: WeatherFreshness, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    draw_weather_bg(c, pal);
    let mut hits = Vec::new();
    let pad = c.px(if w.w == 1 && w.h == 1 { 12 } else { 16 });

    if freshness == WeatherFreshness::Unconfigured || cfg_opt.is_none() {
        c.draw_text(t!("Погода", "Weather", tw: "天氣"), rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(14), 600, SUB_TEXT_RGB, CENTER_VCENTER);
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
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad, pad + c.px(24)), c.px(15), 600, pal.fg, CENTER_VCENTER);
        c.draw_text(t!("Нет свежих данных", "No fresh data", tw: "沒有最新資料"), rect(pad, c.h / 2 - c.px(16), c.w - pad, c.h / 2 + c.px(4)), c.px(12), 400, SUB_TEXT_RGB, CENTER_VCENTER);
        let btn = rect(pad + c.px(16), c.h / 2 + c.px(10), c.w - pad - c.px(16), c.h / 2 + c.px(40));
        let bv = vis(0);
        c.fill_round_rect(btn.left as f32, btn.top as f32, (btn.right - btn.left) as f32, (btn.bottom - btn.top) as f32, c.px(10) as f32, tokens::argb(0xFFFFFF, 26u8.saturating_add((bv.hover_t * 32.0).round() as u8)));
        c.draw_text(t!("Повторить", "Retry", tw: "重試"), btn, c.px(12), 600, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: btn, action: HitAction::WeatherRetry });
        return hits;
    };

    let temp_s = format!("{:.0}\u{00B0}", cache.temp_c);
    let cond_s = weather::weather_label(cache.code);
    if w.w == 1 && w.h == 1 {
        c.draw_text(&cfg.city, rect(pad, pad, c.w - pad - c.px(22), pad + c.px(18)), c.px(12), 600, pal.fg, LEFT_VCENTER);
        draw_weather_icon(c, (c.w - pad - c.px(10)) as f32, (pad + c.px(10)) as f32, c.px(20) as f32, cache.code);
        c.draw_text(&temp_s, rect(pad, c.h / 2 - c.px(24), c.w - pad, c.h / 2 + c.px(22)), c.px(38), 500, pal.fg, LEFT_VCENTER);
        c.draw_text(cond_s, rect(pad, c.h - pad - c.px(18), c.w - pad, c.h - pad), c.px(12), 400, SUB_TEXT_RGB, LEFT_VCENTER);
        return hits;
    }

    let city_w = c.measure_text_width(&cfg.city, c.px(15), 600).min(c.w / 2 - pad);
    c.draw_text(&cfg.city, rect(pad, pad, pad + city_w + c.px(4), pad + c.px(20)), c.px(15), 600, pal.fg, LEFT_VCENTER);
    draw_location_arrow(c, (pad + city_w + c.px(4)) as f32, (pad + c.px(5)) as f32, c.px(10) as f32, tokens::argb(pal.fg, 225));
    if freshness == WeatherFreshness::Stale {
        c.draw_text(t!("Устарело", "Stale", tw: "已過期"), rect(c.w - pad - c.px(110), pad, c.w - pad - c.px(42), pad + c.px(18)), c.px(10), 500, pal.accent, RIGHT_VCENTER);
    }
    let hero_y = pad + c.px(20);
    c.draw_text(&temp_s, rect(pad, hero_y, pad + c.px(118), hero_y + c.px(48)), c.px(42), 500, pal.fg, LEFT_VCENTER);
    draw_weather_icon(c, (c.w - pad - c.px(18)) as f32, (pad + c.px(18)) as f32, c.px(28) as f32, cache.code);
    c.draw_text(cond_s, rect(c.w / 2, pad + c.px(32), c.w - pad, pad + c.px(48)), c.px(12), 500, pal.fg, RIGHT_VCENTER);
    let hilo = tf!("Н:{:.0}° В:{:.0}°", "L:{:.0}° H:{:.0}°", tw: "低:{:.0}° 高:{:.0}°", cache.min_c, cache.max_c);
    c.draw_text(&hilo, rect(c.w / 2 - c.px(10), pad + c.px(49), c.w - pad, pad + c.px(65)), c.px(11), 400, SUB_TEXT_RGB, RIGHT_VCENTER);

    let mut dy = hero_y + c.px(58);
    // Drop hourly strip first on tight heights (`B05`).
    if w.h >= 2 && c.h >= c.px(288) && !cache.hourly.is_empty() {
        c.fill_round_rect(pad as f32, (dy - c.px(4)) as f32, (c.w - pad * 2) as f32, 1.0, 0.0, tokens::argb(0xFFFFFF, 28));
        let labels = weather::format_hourly_labels(&cache.hourly);
        let count = cache.hourly.len().min(6);
        let cw = (c.w - pad * 2).max(1) as f32 / count as f32;
        for (i, hp) in cache.hourly.iter().take(count).enumerate() {
            let x0 = pad + (i as f32 * cw).round() as i32;
            let x1 = pad + ((i + 1) as f32 * cw).round() as i32;
            c.draw_text(&labels[i], rect(x0, dy, x1, dy + c.px(16)), c.px(11), if i == 0 { 600 } else { 400 }, if i == 0 { pal.fg } else { SUB_TEXT_RGB }, CENTER_VCENTER);
            draw_weather_icon(c, (x0 + x1) as f32 * 0.5, (dy + c.px(28)) as f32, c.px(18) as f32, hp.code);
            c.draw_text(&format!("{:.0}\u{00B0}", hp.temp_c), rect(x0, dy + c.px(41), x1, dy + c.px(57)), c.px(12), 600, pal.fg, CENTER_VCENTER);
        }
        dy += c.px(66);
    }

    if w.h >= 2 && !cache.daily.is_empty() && dy + c.px(26) <= c.h - pad {
        c.fill_round_rect(pad as f32, (dy - c.px(3)) as f32, (c.w - pad * 2) as f32, 1.0, 0.0, tokens::argb(0xFFFFFF, 28));
        let days = cache.daily.len().min(5);
        let all_min = cache.daily[..days].iter().fold(f32::INFINITY, |m, d| m.min(d.min_c));
        let all_max = cache.daily[..days].iter().fold(f32::NEG_INFINITY, |m, d| m.max(d.max_c));
        let avail = (c.h - pad - dy).max(c.px(24));
        let row_h = (avail / days as i32).clamp(c.px(22), c.px(30));
        let day_w = c.px(64);
        let icon_cx = pad + day_w + c.px(12);
        let lo_l = icon_cx + c.px(18);
        let lo_r = lo_l + c.px(30);
        let hi_r = c.w - pad;
        let hi_l = hi_r - c.px(30);
        let bar_l = lo_r + c.px(6);
        let bar_w = (hi_l - c.px(6) - bar_l).max(c.px(24));
        for (i, dp) in cache.daily.iter().take(days).enumerate() {
            let y0 = dy + i as i32 * row_h;
            if y0 + row_h > c.h - pad + c.px(2) { break; }
            let lbl = weather::format_daily_label(i, &dp.day_label);
            c.draw_text(&lbl, rect(pad, y0, pad + day_w, y0 + row_h), c.px(12), if i == 0 { 600 } else { 400 }, pal.fg, LEFT_VCENTER);
            draw_weather_icon(c, icon_cx as f32, (y0 + row_h / 2) as f32, c.px(17) as f32, dp.code);
            c.draw_text(&format!("{:.0}\u{00B0}", dp.min_c), rect(lo_l, y0, lo_r, y0 + row_h), c.px(12), 400, SUB_TEXT_RGB, RIGHT_VCENTER);
            draw_temp_bar(c, bar_l, y0 + row_h / 2, bar_w, dp.min_c, dp.max_c, all_min, all_max);
            c.draw_text(&format!("{:.0}\u{00B0}", dp.max_c), rect(hi_l, y0, hi_r, y0 + row_h), c.px(12), 600, pal.fg, RIGHT_VCENTER);
        }
    }
    hits
}
