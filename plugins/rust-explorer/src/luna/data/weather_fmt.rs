//! Language-aware Open-Meteo geocoding URL, hourly slicing index, and localized day/hour labels.
use winrust_common::{Lang, luna::store::HourlyPoint, t};
use super::{calendar, weather_json::Json};

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Maps WinRust UI language to Open-Meteo geocoding ISO-639-1 `language` code.
pub(crate) fn geocoding_lang_code(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "en", Lang::Ru => "ru", Lang::Ja => "ja", Lang::Pt => "pt",
        Lang::Zh | Lang::ZhTw => "zh", Lang::Cs => "cs", Lang::Es => "es", Lang::De => "de",
        Lang::Fr => "fr", Lang::Tr => "tr", Lang::Ko => "ko", Lang::Uk => "uk",
        Lang::Ar => "ar", Lang::Pl => "pl",
    }
}

pub(crate) fn geocoding_url(query: &str, lang: Lang) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=6&format=json&language={}",
        url_encode(query.trim()),
        geocoding_lang_code(lang)
    )
}

pub(super) fn find_hourly_start(h_times: &[Json], current_time: Option<&str>) -> usize {
    let Some(prefix) = current_time.and_then(|s| s.get(..13)) else { return 0; };
    if let Some(i) = h_times.iter().position(|v| v.as_str().is_some_and(|t| t.starts_with(prefix))) {
        return i;
    }
    h_times.iter().position(|v| v.as_str().is_some_and(|t| t.get(..13).is_some_and(|p| p >= prefix))).unwrap_or(0)
}

fn parse_ymd(s: &str) -> Option<(i32, u8, u8)> {
    let b = s.as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' { return None; }
    Some((s.get(0..4)?.parse().ok()?, s.get(5..7)?.parse().ok()?, s.get(8..10)?.parse().ok()?))
}

pub(crate) fn format_hour_label_in(idx: usize, raw: &str, lang: Lang) -> String {
    if idx == 0 {
        return match lang { Lang::Ru => "Сейчас", Lang::ZhTw => "現在", _ => "Now" }.to_string();
    }
    let hh = raw.split(':').next().unwrap_or(raw).trim();
    match lang {
        Lang::Ru => format!("{hh}ч"),
        Lang::ZhTw => format!("{hh}時"),
        _ => format!("{hh}h"),
    }
}

pub(crate) fn format_hourly_labels(hourly: &[HourlyPoint]) -> Vec<String> {
    hourly.iter().enumerate().map(|(i, hp)| {
        if i == 0 { t!("Сейчас", "Now", tw: "現在").to_string() }
        else { format_hour_label_in(i, &hp.hour_label, winrust_common::lang()) }
    }).collect()
}

#[cfg(test)]
pub(crate) fn format_daily_label_in(idx: usize, raw: &str, lang: Lang) -> String {
    if idx == 0 {
        return match lang { Lang::Ru => "Сегодня", Lang::ZhTw => "今天", _ => "Today" }.to_string();
    }
    let Some((y, m, d)) = parse_ymd(raw) else { return raw.to_string(); };
    let mon0 = calendar::weekday_mon0(y, m, d) as usize;
    match lang {
        Lang::Ru => ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"][mon0 % 7].to_string(),
        Lang::ZhTw => ["一", "二", "三", "四", "五", "六", "日"][mon0 % 7].to_string(),
        _ => ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"][mon0 % 7].to_string(),
    }
}

pub(crate) fn format_daily_label(idx: usize, raw: &str) -> String {
    if idx == 0 { return t!("Сегодня", "Today", tw: "今天").to_string(); }
    let Some((y, m, d)) = parse_ymd(raw) else { return raw.to_string(); };
    calendar::weekday_short(calendar::weekday_mon0(y, m, d) as usize, true).to_string()
}
