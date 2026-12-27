//! Six compact IslandApp OLED telemetry mini-tiles for the `2×2` weather card.
use winrust_common::{luna::{store::WeatherCache, tokens}, t, tf};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    surface::Canvas,
    surface_oled::{OLED_BLUE_RGB, OLED_CYAN_RGB, OLED_MUTED_RGB, OLED_TEXT_RGB, OLED_TILE_RGB, draw_uv_bar},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const SUN_GOLD_RGB: u32 = 0xFFD166;
const RAIN_BLUE_RGB: u32 = 0x64D2FF;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn tile_bg(c: &Canvas, r: RECT) {
    let rad = c.px(10) as f32;
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    c.fill_round_rect(r.left as f32, r.top as f32, w, h, rad, tokens::argb(OLED_TILE_RGB, 232));
    c.stroke_round_rect(r.left as f32, r.top as f32, w, h, rad, 1.0, tokens::argb(0xFFFFFF, 22));
}

fn draw_wind_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("Ветер", "Wind", tw: "風速"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    let cx = (r.left + r.right) as f32 * 0.5;
    let cy = (r.top + c.px(17)) as f32 + ((r.bottom - r.top - c.px(32)) as f32 * 0.5).max(8.0);
    let rad = ((r.bottom - r.top - c.px(38)) as f32 * 0.42).clamp(9.0, 16.0);
    c.stroke_arc(cx, cy, rad, 1.3, 0.0, 360.0, tokens::argb(0xFFFFFF, 46));
    let ang = ((cache.wind_deg as f32) - 90.0).to_radians();
    let tip = PointF { X: cx + ang.cos() * (rad - 1.5), Y: cy + ang.sin() * (rad - 1.5) };
    let tail = PointF { X: cx - ang.cos() * (rad * 0.65), Y: cy - ang.sin() * (rad * 0.65) };
    c.draw_line(tail.X, tail.Y, tip.X, tip.Y, 1.8, tokens::argb(OLED_CYAN_RGB, 255));
    c.fill_circle(tip.X, tip.Y, 2.5, tokens::argb(OLED_TEXT_RGB, 255));
    let val = tf!("{:.0} км/ч", "{:.0} km/h", tw: "{:.0} km/h", cache.wind_kmh);
    c.draw_text(&val, rect(r.left + pad, r.bottom - c.px(17), r.right - pad, r.bottom - c.px(3)), c.px(10), 600, OLED_TEXT_RGB, CENTER_VCENTER);
}

fn draw_humidity_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("Влажность", "Humidity", tw: "濕度"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    c.draw_text(&format!("{}%", cache.humidity_pct), rect(r.left + pad, r.top + c.px(18), r.right - pad, r.top + c.px(38)), c.px(16), 700, OLED_TEXT_RGB, LEFT_VCENTER);
    let bx = r.left + pad;
    let bw = (r.right - r.left - pad * 2).max(16) as f32;
    let by = r.top + c.px(42);
    let bh = c.px(5).max(4) as f32;
    c.fill_round_rect(bx as f32, by as f32, bw, bh, bh * 0.5, tokens::argb(0xFFFFFF, 28));
    let fw = (bw * (cache.humidity_pct as f32 / 100.0).clamp(0.0, 1.0)).max(bh);
    c.fill_round_rect(bx as f32, by as f32, fw, bh, bh * 0.5, tokens::argb(OLED_BLUE_RGB, 255));
    let dew = tf!("Роса {:.0}°", "Dew {:.0}°", tw: "露點 {:.0}°", cache.dew_point_c);
    c.draw_text(&dew, rect(r.left + pad, r.bottom - c.px(16), r.right - pad, r.bottom - c.px(3)), c.px(9), 400, OLED_MUTED_RGB, LEFT_VCENTER);
}

fn draw_pressure_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("Давление", "Pressure", tw: "氣壓"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    let cx = (r.left + r.right) as f32 * 0.5;
    let cy = r.bottom as f32 - c.px(21) as f32;
    let rad = ((r.right - r.left - pad * 2) as f32 * 0.34).clamp(11.0, 20.0);
    c.stroke_arc(cx, cy, rad, 3.0, 175.0, 190.0, tokens::argb(0xFFFFFF, 34));
    let norm = ((cache.pressure_hpa as f32 - 970.0) / 80.0).clamp(0.0, 1.0);
    let col = if cache.pressure_rising > 0 { 0x30D158 } else if cache.pressure_rising < 0 { 0xFF9F0A } else { OLED_CYAN_RGB };
    c.stroke_arc(cx, cy, rad, 3.0, 175.0, 190.0 * norm.max(0.06), tokens::argb(col, 255));
    let ang = (175.0 + 190.0 * norm).to_radians();
    c.fill_circle(cx + ang.cos() * rad, cy + ang.sin() * rad, 3.0, tokens::argb(OLED_TEXT_RGB, 255));
    let arrow = if cache.pressure_rising > 0 { " ↑" } else if cache.pressure_rising < 0 { " ↓" } else { "" };
    let val = if cache.pressure_hpa > 0 { format!("{}{arrow}", cache.pressure_hpa) } else { "—".into() };
    c.draw_text(&val, rect(r.left + pad, r.bottom - c.px(18), r.right - pad, r.bottom - c.px(3)), c.px(10), 600, OLED_TEXT_RGB, CENTER_VCENTER);
}

fn draw_sun_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("Солнце", "Sun", tw: "日照"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    let cx = (r.left + r.right) as f32 * 0.5;
    let hor_y = r.bottom as f32 - c.px(22) as f32;
    let rad = ((r.right - r.left - pad * 2) as f32 * 0.34).clamp(11.0, 19.0);
    c.draw_line(r.left as f32 + pad as f32, hor_y, r.right as f32 - pad as f32, hor_y, 1.0, tokens::argb(0xFFFFFF, 46));
    c.stroke_arc(cx, hor_y, rad, 2.2, 180.0, 180.0, tokens::argb(SUN_GOLD_RGB, 210));
    c.fill_circle(cx + rad * 0.25, hor_y - rad * 0.92, 3.2, tokens::argb(SUN_GOLD_RGB, 255));
    let sr = if cache.sunrise.is_empty() { "--:--" } else { &cache.sunrise };
    let ss = if cache.sunset.is_empty() { "--:--" } else { &cache.sunset };
    c.draw_text(sr, rect(r.left + pad, r.bottom - c.px(16), cx as i32, r.bottom - c.px(3)), c.px(8), 500, OLED_TEXT_RGB, LEFT_VCENTER);
    c.draw_text(ss, rect(cx as i32, r.bottom - c.px(16), r.right - pad, r.bottom - c.px(3)), c.px(8), 500, OLED_MUTED_RGB, RIGHT_VCENTER);
}

fn draw_precip_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("Осадки", "Precip", tw: "降雨"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    let cols = 5usize;
    let rows = 3usize;
    let lit = ((cache.precip_today_mm / 0.5).ceil() as usize).min(cols * rows);
    let gw = (r.right - r.left - pad * 2) as f32;
    let gh = (r.bottom - r.top - c.px(38)) as f32;
    let sx = gw / (cols as f32);
    let sy = (gh / (rows as f32)).max(6.0);
    for ry in 0..rows {
        for rx in 0..cols {
            let idx = (rows - 1 - ry) * cols + rx;
            let dx = r.left as f32 + pad as f32 + (rx as f32 + 0.5) * sx;
            let dy = r.top as f32 + c.px(20) as f32 + (ry as f32 + 0.5) * sy;
            let on = idx < lit;
            c.fill_circle(dx, dy, 2.2, if on { tokens::argb(RAIN_BLUE_RGB, 245) } else { tokens::argb(0xFFFFFF, 26) });
        }
    }
    let val = tf!("{:.1} мм", "{:.1} mm", tw: "{:.1} mm", cache.precip_today_mm);
    c.draw_text(&val, rect(r.left + pad, r.bottom - c.px(17), r.right - pad, r.bottom - c.px(3)), c.px(10), 600, OLED_TEXT_RGB, CENTER_VCENTER);
}

fn draw_uv_tile(c: &Canvas, r: RECT, cache: &WeatherCache) {
    tile_bg(c, r);
    let pad = c.px(7);
    c.draw_text(t!("УФ", "UV", tw: "紫外線"), rect(r.left + pad, r.top + c.px(4), r.right - pad, r.top + c.px(16)), c.px(9), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    let val = format!("{:.1}", cache.uv_index);
    c.draw_text(&val, rect(r.left + pad, r.top + c.px(18), r.right - pad, r.top + c.px(38)), c.px(16), 700, OLED_TEXT_RGB, LEFT_VCENTER);
    let bx = (r.left + pad) as f32;
    let bw = (r.right - r.left - pad * 2).max(16) as f32;
    let by = (r.top + c.px(42)) as f32;
    let bh = c.px(5).max(4) as f32;
    draw_uv_bar(c, bx, by, bw, bh);
    let dot_x = bx + bw * (cache.uv_index / 11.0).clamp(0.0, 1.0);
    c.fill_circle(dot_x, by + bh * 0.5, bh * 0.8, tokens::argb(OLED_TEXT_RGB, 255));
    let sub = tf!("Завтра {:.0}", "Tmrw {:.0}", tw: "明日 {:.0}", cache.uv_tomorrow);
    c.draw_text(&sub, rect(r.left + pad, r.bottom - c.px(16), r.right - pad, r.bottom - c.px(3)), c.px(9), 400, OLED_MUTED_RGB, LEFT_VCENTER);
}

/// Renders the `3×2` telemetry grid inside `area`.
pub(super) fn render_telemetry_grid(c: &Canvas, area: RECT, cache: &WeatherCache) {
    let gap = c.px(6);
    let cw = (area.right - area.left - gap * 2) / 3;
    let ch = (area.bottom - area.top - gap) / 2;
    if cw < c.px(40) || ch < c.px(40) { return; }
    let cell = |col: i32, row: i32| {
        let x0 = area.left + col * (cw + gap);
        let y0 = area.top + row * (ch + gap);
        rect(x0, y0, x0 + cw, y0 + ch)
    };
    draw_wind_tile(c, cell(0, 0), cache);
    draw_humidity_tile(c, cell(1, 0), cache);
    draw_pressure_tile(c, cell(2, 0), cache);
    draw_sun_tile(c, cell(0, 1), cache);
    draw_precip_tile(c, cell(1, 1), cache);
    draw_uv_tile(c, cell(2, 1), cache);
}
