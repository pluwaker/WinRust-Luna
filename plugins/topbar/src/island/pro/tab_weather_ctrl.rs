//! Tabs 6 (`Weather` — atmospheric card, 7-col strip, 2×3 telemetry) and 7 (`Controls` — toggles, load, brightness, power).

use super::super::*;
use super::monitors::MonitorSnapshot;
use super::wave::*;
use std::f32::consts::PI;
use winrust_common::luna::store::{WeatherCache, WeatherConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WeatherHit {
    Hourly,
    Weekly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CtrlHit {
    Wifi,
    Bt,
    DarkTheme,
    Brightness,
    Power(u8), // 0 lock, 1 sleep, 2 restart, 3 shutdown
}

pub(super) fn weather_hits(area: RECT) -> Vec<(RECT, WeatherHit)> {
    let lx = area.left + (area.right - area.left) * 34 / 100 + sc(8);
    let rx = area.right;
    let mid = (lx + rx) / 2;
    vec![
        (RECT { left: lx, top: area.top, right: mid - sc(3), bottom: area.top + sc(26) }, WeatherHit::Hourly),
        (RECT { left: mid + sc(3), top: area.top, right: rx, bottom: area.top + sc(26) }, WeatherHit::Weekly),
    ]
}

fn wmo_glyph(code: u16) -> (&'static str, &'static str, u32, u32) {
    match code {
        0 => ("\u{E706}", t!("Ясно", "Clear", ar: "صافٍ", ja: "快晴", pt: "Limpo", zh: "晴朗", es: "Despejado", de: "Klar", fr: "Clair", tr: "Açık", tw: "晴朗", uk: "Ясно", pl: "Bezchmurnie"), rgb(32, 74, 135), rgb(16, 30, 62)),
        1..=3 => ("\u{E753}", t!("Облачно", "Cloudy", ar: "غائم", ja: "曇り", pt: "Nublado", zh: "多云", es: "Nublado", de: "Bewölkt", fr: "Nuageux", tr: "Bulutlu", tw: "多雲", uk: "Хмарно", pl: "Pochmurno"), rgb(42, 62, 98), rgb(18, 22, 36)),
        45 | 48 => ("\u{E9C0}", t!("Туман", "Fog", ar: "ضباب", ja: "霧", pt: "Nevoeiro", zh: "雾", es: "Niebla", de: "Nebel", fr: "Brouillard", tr: "Sis", tw: "霧", uk: "Туман", pl: "Mgła"), rgb(58, 64, 78), rgb(22, 24, 30)),
        51..=67 | 80..=82 => ("\u{E9C4}", t!("Дождь", "Rain", ar: "مطر", ja: "雨", pt: "Chuva", zh: "雨", es: "Lluvia", de: "Regen", fr: "Pluie", tr: "Yağmur", tw: "雨", uk: "Дощ", pl: "Deszcz"), rgb(26, 56, 108), rgb(12, 22, 46)),
        71..=77 | 85..=86 => ("\u{E9C8}", t!("Снег", "Snow", ar: "ثلج", ja: "雪", pt: "Neve", zh: "雪", es: "Nieve", de: "Schnee", fr: "Neige", tr: "Kar", tw: "雪", uk: "Сніг", pl: "Śnieg"), rgb(48, 72, 114), rgb(20, 28, 48)),
        _ => ("\u{E9C6}", t!("Гроза", "Storm", ar: "عاصفة", ja: "雷雨", pt: "Tempestade", zh: "雷暴", es: "Tormenta", de: "Sturm", fr: "Orage", tr: "Fırtına", tw: "雷雨", uk: "Гроза", pl: "Burza"), rgb(52, 36, 92), rgb(18, 14, 34)),
    }
}

pub(super) unsafe fn draw_weather(
    dc: HDC,
    area: RECT,
    cfg: Option<&WeatherConfig>,
    cache: Option<&WeatherCache>,
    weekly: bool,
    fonts: &Fonts,
    accent: u32,
) {
    let lw = (area.right - area.left) * 34 / 100;
    let left_card = RECT { left: area.left, top: area.top, right: area.left + lw, bottom: area.bottom };
    let (code, top_c, bot_c, desc) = match cache {
        Some(c) => { let (g, d, t, b) = wmo_glyph(c.code); (g, t, b, d) }
        None => ("\u{E753}", rgb(28, 40, 68), rgb(14, 16, 26), t!("Нет данных", "No data", ar: "لا بيانات", ja: "データなし", pt: "Sem dados", zh: "无数据", es: "Sin datos", de: "Keine Daten", fr: "Aucune donnée", tr: "Veri yok", tw: "無資料", uk: "Немає даних", pl: "Brak danych")),
    };
    draw_gradient_rect(dc, left_card, top_c, bot_c, sc(20) as f32);
    draw_rounded_stroke(dc, left_card, CARD_LINE, 1.0, sc(20) as f32, 140);
    SelectObject(dc, fonts.small);
    let city = cfg.map(|c| c.city.as_str()).unwrap_or("—");
    text(dc, city, RECT { left: left_card.left + sc(14), top: left_card.top + sc(14), right: left_card.right - sc(14), bottom: left_card.top + sc(32) }, FG_WHITE, DT_LEFT);
    SelectObject(dc, fonts.art);
    text(dc, code, RECT { left: left_card.left + sc(14), top: left_card.top + sc(44), right: left_card.right - sc(14), bottom: left_card.top + sc(80) }, FG_WHITE, DT_CENTER);
    SelectObject(dc, fonts.big);
    let temp = cache.map(|c| format!("{:.0}°", c.temp_c.round())).unwrap_or_else(|| "—".into());
    text(dc, &temp, RECT { left: left_card.left + sc(14), top: left_card.top + sc(86), right: left_card.right - sc(14), bottom: left_card.top + sc(136) }, FG_WHITE, DT_CENTER);
    SelectObject(dc, fonts.semi);
    text(dc, desc, RECT { left: left_card.left + sc(14), top: left_card.top + sc(142), right: left_card.right - sc(14), bottom: left_card.top + sc(166) }, FG_WHITE, DT_CENTER);
    SelectObject(dc, fonts.small);
    let hl = cache.map(|c| format!("H {:.0}°  ·  L {:.0}°", c.max_c.round(), c.min_c.round())).unwrap_or_default();
    text(dc, &hl, RECT { left: left_card.left + sc(14), top: left_card.bottom - sc(38), right: left_card.right - sc(14), bottom: left_card.bottom - sc(16) }, FG_DIM, DT_CENTER);

    // Right side: Часы / Неделя toggle + 7-col strip + 2×3 telemetry tiles
    let lx = left_card.right + sc(8);
    let mid = (lx + area.right) / 2;
    let h_r = RECT { left: lx, top: area.top, right: mid - sc(3), bottom: area.top + sc(26) };
    let w_r = RECT { left: mid + sc(3), top: area.top, right: area.right, bottom: area.top + sc(26) };
    round_fill(dc, h_r, if !weekly { mix(OLED_BG, accent, 0.35) } else { CARD_ALT }, sc(12) as f32);
    round_fill(dc, w_r, if weekly { mix(OLED_BG, accent, 0.35) } else { CARD_ALT }, sc(12) as f32);
    text(dc, t!("Часы", "Hourly", ar: "بالساعة", ja: "時間", pt: "Horas", zh: "逐时", es: "Horas", de: "Stündlich", fr: "Heures", tr: "Saatlik", tw: "逐時", uk: "Години", pl: "Godz."), h_r, if !weekly { FG_WHITE } else { FG_DIM }, DT_CENTER);
    text(dc, t!("Неделя", "Week", ar: "أسبوع", ja: "週間", pt: "Semana", zh: "每周", es: "Semana", de: "Woche", fr: "Semaine", tr: "Hafta", tw: "每週", uk: "Тиждень", pl: "Tydzień"), w_r, if weekly { FG_WHITE } else { FG_DIM }, DT_CENTER);

    let strip = RECT { left: lx, top: area.top + sc(32), right: area.right, bottom: area.top + sc(96) };
    draw_card(dc, strip, CARD_BG, CARD_LINE, sc(14) as f32);
    let cw = (strip.right - strip.left - sc(12)) / 7;
    if let Some(c) = cache {
        for i in 0..7 {
            let x = strip.left + sc(6) + i as i32 * cw;
            let col_r = RECT { left: x, top: strip.top + sc(6), right: x + cw, bottom: strip.bottom - sc(6) };
            if weekly {
                if let Some(d) = c.daily.get(i) {
                    text(dc, &d.day_label, RECT { bottom: col_r.top + sc(16), ..col_r }, FG_DIM, DT_CENTER);
                    SelectObject(dc, fonts.glyph);
                    text(dc, wmo_glyph(d.code).0, RECT { top: col_r.top + sc(16), bottom: col_r.top + sc(34), ..col_r }, SKY_BLUE, DT_CENTER);
                    SelectObject(dc, fonts.small);
                    text(dc, &format!("{:.0}°/{:.0}°", d.max_c.round(), d.min_c.round()), RECT { top: col_r.top + sc(34), ..col_r }, FG_WHITE, DT_CENTER);
                }
            } else if let Some(h) = c.hourly.get(i) {
                text(dc, &h.hour_label, RECT { bottom: col_r.top + sc(16), ..col_r }, FG_DIM, DT_CENTER);
                SelectObject(dc, fonts.glyph);
                text(dc, wmo_glyph(h.code).0, RECT { top: col_r.top + sc(16), bottom: col_r.top + sc(34), ..col_r }, SKY_BLUE, DT_CENTER);
                SelectObject(dc, fonts.small);
                text(dc, &format!("{:.0}°", h.temp_c.round()), RECT { top: col_r.top + sc(34), ..col_r }, FG_WHITE, DT_CENTER);
            }
        }
    }

    // 2×3 telemetry tiles
    let gt = strip.bottom + sc(8);
    let tw = (area.right - lx - sc(12)) / 3;
    let th = (area.bottom - gt - sc(6)) / 2;
    let c = cache.cloned().unwrap_or_default();
    let tile = |idx: i32| -> RECT {
        let (col, row) = (idx % 3, idx / 3);
        let x = lx + col * (tw + sc(6));
        let y = gt + row * (th + sc(6));
        RECT { left: x, top: y, right: x + tw, bottom: y + th }
    };
    let titles = [
        t!("Ветер", "Wind", ar: "الرياح", ja: "風", pt: "Vento", zh: "风速", es: "Viento", de: "Wind", fr: "Vent", tr: "Rüzgar", tw: "風速", uk: "Вітер", pl: "Wiatr"),
        t!("Влажность", "Humidity", ar: "الرطوبة", ja: "湿度", pt: "Umidade", zh: "湿度", es: "Humedad", de: "Feuchte", fr: "Humidité", tr: "Nem", tw: "濕度", uk: "Вологість", pl: "Wilgotn."),
        t!("Давление", "Pressure", ar: "الضغط", ja: "気圧", pt: "Pressão", zh: "气压", es: "Presión", de: "Druck", fr: "Pression", tr: "Basınç", tw: "氣壓", uk: "Тиск", pl: "Ciśnien."),
        t!("Солнце", "Sun", ar: "الشمس", ja: "日の出", pt: "Sol", zh: "日出日落", es: "Sol", de: "Sonne", fr: "Soleil", tr: "Güneş", tw: "日出日落", uk: "Сонце", pl: "Słońce"),
        t!("Осадки", "Precip", ar: "الهطول", ja: "降水", pt: "Chuva", zh: "降水", es: "Lluvia", de: "Nieders.", fr: "Pluie", tr: "Yağış", tw: "降水", uk: "Опади", pl: "Opady"),
        t!("УФ", "UV", ar: "الأشعة", ja: "UV", pt: "UV", zh: "紫外线", es: "UV", de: "UV", fr: "UV", tr: "UV", tw: "紫外線", uk: "УФ", pl: "UV"),
    ];
    for i in 0..6 {
        let r = tile(i);
        draw_card(dc, r, CARD_BG, CARD_LINE, sc(12) as f32);
        SelectObject(dc, fonts.small);
        text(dc, titles[i as usize], RECT { left: r.left + sc(8), top: r.top + sc(4), right: r.right - sc(8), bottom: r.top + sc(18) }, FG_DIM, DT_LEFT);
        let mid_y = (r.top + r.bottom) as f32 * 0.56;
        match i {
            0 => {
                let (cx, cy, rad) = (r.right as f32 - sc(22) as f32, mid_y, sc(14) as f32);
                draw_arc_span(dc, cx, cy, rad, 1.5, 0.0, 360.0, CARD_LINE, 220);
                let ang = (c.wind_deg as f32 - 90.0) * PI / 180.0;
                draw_line(dc, cx, cy, cx + ang.cos() * (rad - 3.0), cy + ang.sin() * (rad - 3.0), SKY_BLUE, 2.0, 255);
                SelectObject(dc, fonts.semi);
                text(dc, &format!("{:.0} km/h", c.wind_kmh), RECT { left: r.left + sc(8), top: r.top + sc(22), right: r.right - sc(40), bottom: r.bottom - sc(6) }, FG_WHITE, DT_LEFT);
            }
            1 => {
                SelectObject(dc, fonts.semi);
                text(dc, &format!("{}%", c.humidity_pct), RECT { left: r.left + sc(8), top: r.top + sc(18), right: r.right - sc(8), bottom: r.top + sc(38) }, FG_WHITE, DT_LEFT);
                draw_progress(dc, RECT { left: r.left + sc(8), top: r.bottom - sc(16), right: r.right - sc(8), bottom: r.bottom - sc(10) }, c.humidity_pct as f32 / 100.0, CARD_LINE, SKY_BLUE);
            }
            2 => {
                let pf = ((c.pressure_hpa as f32 - 960.0) / 100.0).clamp(0.0, 1.0);
                draw_arc_span(dc, r.right as f32 - sc(22) as f32, mid_y + sc(2) as f32, sc(12) as f32, 3.0, 140.0, 260.0, CARD_LINE, 220);
                draw_arc_span(dc, r.right as f32 - sc(22) as f32, mid_y + sc(2) as f32, sc(12) as f32, 3.0, 140.0, 260.0 * pf, accent, 255);
                let arr = match c.pressure_rising.cmp(&0) { std::cmp::Ordering::Greater => "↑", std::cmp::Ordering::Less => "↓", _ => "→" };
                SelectObject(dc, fonts.semi);
                text(dc, &format!("{} {arr}", c.pressure_hpa), RECT { left: r.left + sc(8), top: r.top + sc(22), right: r.right - sc(38), bottom: r.bottom - sc(6) }, FG_WHITE, DT_LEFT);
            }
            3 => {
                draw_arc_span(dc, (r.left + r.right) as f32 * 0.5, r.bottom as f32 - sc(18) as f32, sc(26) as f32, 2.0, 180.0, 180.0, WAVE_AMBER, 210);
                draw_circle(dc, (r.left + r.right) as f32 * 0.5, r.bottom as f32 - sc(44) as f32, 3.5, CAPS_YELLOW, 255);
                let ss = format!("{}  {}", c.sunrise, c.sunset);
                text(dc, &ss, RECT { left: r.left + sc(6), top: r.bottom - sc(20), right: r.right - sc(6), bottom: r.bottom - sc(4) }, FG_WHITE, DT_CENTER);
            }
            4 => {
                SelectObject(dc, fonts.semi);
                text(dc, &format!("{:.1} mm", c.precip_today_mm), RECT { left: r.left + sc(8), top: r.top + sc(18), right: r.right - sc(8), bottom: r.top + sc(38) }, FG_WHITE, DT_LEFT);
                let dots = ((c.precip_today_mm / 1.5).ceil() as i32).clamp(0, 6);
                for d in 0..6 {
                    let cx = r.left as f32 + sc(14 + d * 12) as f32;
                    draw_circle(dc, cx, r.bottom as f32 - sc(12) as f32, 3.5, if d < dots { SKY_BLUE } else { CARD_LINE }, 255);
                }
            }
            _ => {
                SelectObject(dc, fonts.semi);
                text(dc, &format!("{:.1}  (→{:.1})", c.uv_index, c.uv_tomorrow), RECT { left: r.left + sc(8), top: r.top + sc(18), right: r.right - sc(8), bottom: r.top + sc(38) }, FG_WHITE, DT_LEFT);
                draw_rainbow_bar(dc, RECT { left: r.left + sc(8), top: r.bottom - sc(16), right: r.right - sc(8), bottom: r.bottom - sc(10) }, c.uv_index / 11.0);
            }
        }
    }
}

pub(super) fn ctrl_hits(area: RECT) -> Vec<(RECT, CtrlHit)> {
    let mut out = Vec::new();
    let tw = (area.right - area.left - sc(16)) / 3;
    for (i, h) in [CtrlHit::Wifi, CtrlHit::Bt, CtrlHit::DarkTheme].into_iter().enumerate() {
        let x = area.left + i as i32 * (tw + sc(8));
        out.push((RECT { left: x, top: area.top, right: x + tw, bottom: area.top + sc(56) }, h));
    }
    let br_y = area.top + sc(168);
    out.push((RECT { left: area.left + sc(12), top: br_y, right: area.right - sc(12), bottom: br_y + sc(30) }, CtrlHit::Brightness));
    let pw = (area.right - area.left - sc(24)) / 4;
    let py = area.bottom - sc(46);
    for i in 0..4u8 {
        let x = area.left + i as i32 * (pw + sc(8));
        out.push((RECT { left: x, top: py, right: x + pw, bottom: area.bottom }, CtrlHit::Power(i)));
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_controls(
    dc: HDC,
    area: RECT,
    wifi_on: bool,
    bt_on: bool,
    dark_on: bool,
    brightness: i32,
    snap: &MonitorSnapshot,
    fonts: &Fonts,
    accent: u32,
) {
    let tw = (area.right - area.left - sc(16)) / 3;
    let tiles = [
        (wifi_on, "\u{E701}", "Wi-Fi"),
        (bt_on, "\u{E702}", "Bluetooth"),
        (dark_on, "\u{E708}", t!("Тёмная тема", "Dark theme", ar: "الوضع الداكن", ja: "ダークテーマ", pt: "Tema escuro", zh: "深色主题", es: "Tema oscuro", de: "Dunkles Design", fr: "Thème sombre", tr: "Koyu tema", tw: "深色主題", uk: "Темна тема", pl: "Ciemny motyw")),
    ];
    for (i, (on, ic, lbl)) in tiles.into_iter().enumerate() {
        let x = area.left + i as i32 * (tw + sc(8));
        let r = RECT { left: x, top: area.top, right: x + tw, bottom: area.top + sc(56) };
        draw_card(dc, r, if on { mix(OLED_BG, accent, 0.25) } else { CARD_BG }, if on { accent } else { CARD_LINE }, sc(16) as f32);
        SelectObject(dc, fonts.art);
        text(dc, ic, RECT { left: r.left + sc(12), top: r.top, right: r.left + sc(42), bottom: r.bottom }, if on { accent } else { FG_DIM }, DT_CENTER);
        SelectObject(dc, fonts.semi);
        text(dc, lbl, RECT { left: r.left + sc(46), top: r.top, right: r.right - sc(12), bottom: r.bottom }, if on { FG_WHITE } else { FG_DIM }, DT_LEFT);
    }

    // System load bars (CPU / RAM / GPU / Net)
    let load_r = RECT { left: area.left, top: area.top + sc(66), right: area.right, bottom: area.top + sc(150) };
    draw_card(dc, load_r, CARD_BG, CARD_LINE, sc(16) as f32);
    let lw = (load_r.right - load_r.left - sc(48)) / 4;
    let net_mb = (snap.down_bps as f32 / 1_048_576.0).clamp(0.0, 100.0);
    let bars = [
        ("CPU", snap.cpu_pct as f32, format!("{}%", snap.cpu_pct), SKY_BLUE),
        ("RAM", snap.ram_pct as f32, format!("{}%", snap.ram_pct), accent),
        ("GPU", snap.gpu_pct as f32, format!("{}%", snap.gpu_pct), OK_GREEN),
        ("Net", net_mb, format!("{:.1}M/s", snap.down_bps as f32 / 1_048_576.0), WAVE_AMBER),
    ];
    for (i, (k, pct, val, col)) in bars.into_iter().enumerate() {
        let x = load_r.left + sc(12) + i as i32 * (lw + sc(8));
        SelectObject(dc, fonts.small);
        text(dc, k, RECT { left: x, top: load_r.top + sc(10), right: x + lw / 2, bottom: load_r.top + sc(28) }, FG_DIM, DT_LEFT);
        SelectObject(dc, fonts.semi);
        text(dc, &val, RECT { left: x + lw / 2, top: load_r.top + sc(10), right: x + lw, bottom: load_r.top + sc(28) }, FG_WHITE, DT_RIGHT);
        draw_progress(dc, RECT { left: x, top: load_r.top + sc(42), right: x + lw, bottom: load_r.top + sc(50) }, pct / 100.0, CARD_LINE, col);
        let sub = if i == 3 { format!("↑ {:.1} MB/s", snap.up_bps as f32 / 1_048_576.0) } else { String::new() };
        SelectObject(dc, fonts.small);
        text(dc, &sub, RECT { left: x, top: load_r.top + sc(56), right: x + lw, bottom: load_r.bottom - sc(8) }, FG_DIM, DT_LEFT);
    }

    // Brightness slider
    let br_r = RECT { left: area.left, top: area.top + sc(158), right: area.right, bottom: area.top + sc(200) };
    draw_card(dc, br_r, CARD_BG, CARD_LINE, sc(16) as f32);
    SelectObject(dc, fonts.glyph);
    text(dc, G_SUN, RECT { left: br_r.left + sc(10), top: br_r.top, right: br_r.left + sc(34), bottom: br_r.bottom }, CAPS_YELLOW, DT_CENTER);
    let cy = (br_r.top + br_r.bottom) / 2;
    draw_progress(dc, RECT { left: br_r.left + sc(40), top: cy - sc(4), right: br_r.right - sc(54), bottom: cy + sc(4) }, brightness.clamp(0, 100) as f32 / 100.0, CARD_LINE, CAPS_YELLOW);
    SelectObject(dc, fonts.semi);
    text(dc, &format!("{brightness}%"), RECT { left: br_r.right - sc(50), top: br_r.top, right: br_r.right - sc(12), bottom: br_r.bottom }, FG_WHITE, DT_RIGHT);

    // Bottom 4 power buttons
    let pw = (area.right - area.left - sc(24)) / 4;
    let py = area.bottom - sc(46);
    let p_btns = [
        ("\u{E72E}", t!("Блок", "Lock", ar: "قفل", ja: "ロック", pt: "Bloquear", zh: "锁定", es: "Bloquear", de: "Sperren", fr: "Verrouil.", tr: "Kilitle", tw: "鎖定", uk: "Блок", pl: "Blokuj"), FG_WHITE),
        ("\u{E708}", t!("Сон", "Sleep", ar: "سكون", ja: "スリープ", pt: "Suspender", zh: "睡眠", es: "Suspender", de: "Energie sp.", fr: "Veille", tr: "Uyku", tw: "睡眠", uk: "Сон", pl: "Uśpij"), SKY_BLUE),
        ("\u{E777}", t!("Перезагрузка", "Restart", ar: "إعادة", ja: "再起動", pt: "Reiniciar", zh: "重启", es: "Reiniciar", de: "Neustart", fr: "Redémarrer", tr: "Yeniden", tw: "重新啟動", uk: "Перезапуст.", pl: "Restart"), WAVE_AMBER),
        ("\u{E7E8}", t!("Выкл", "Shut down", ar: "إيقاف", ja: "終了", pt: "Desligar", zh: "关机", es: "Apagar", de: "Ausschalten", fr: "Éteindre", tr: "Kapat", tw: "關機", uk: "Вимкн.", pl: "Wyłącz"), WAVE_CRIMSON),
    ];
    for (i, (ic, lbl, col)) in p_btns.into_iter().enumerate() {
        let x = area.left + i as i32 * (pw + sc(8));
        let r = RECT { left: x, top: py, right: x + pw, bottom: area.bottom };
        draw_card(dc, r, CARD_BG, mix(CARD_LINE, col, 0.28), sc(14) as f32);
        SelectObject(dc, fonts.glyph);
        text(dc, ic, RECT { left: r.left + sc(10), top: r.top, right: r.left + sc(32), bottom: r.bottom }, col, DT_CENTER);
        SelectObject(dc, fonts.small);
        text(dc, lbl, RECT { left: r.left + sc(34), top: r.top, right: r.right - sc(6), bottom: r.bottom }, FG_WHITE, DT_LEFT);
    }
}
