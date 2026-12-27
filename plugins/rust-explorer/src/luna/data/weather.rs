//! Open-Meteo geocoding and forecast fetcher via `System32\curl.exe` with 30m cache TTL and backoff (B10).
use std::{
    cell::RefCell,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use winrust_common::{
    luna::store::{
        DailyPoint, HourlyPoint, WeatherCache, WeatherConfig, WeatherFreshness,
        load_weather_cache, load_weather_config, save_weather_cache, weather_freshness,
    },
    t,
};
use super::{weather_fmt, weather_json::{self, Json}};
pub(crate) use super::weather_fmt::{format_daily_label, format_hourly_labels};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CACHE_TTL_MS: u64 = 30 * 60 * 1000;
const BACKOFF_SECS: [u64; 4] = [60, 300, 900, 1800];

struct WeatherRuntime {
    cfg: Option<WeatherConfig>,
    cache: Option<WeatherCache>,
    in_flight: bool,
    rx: Option<Receiver<Result<WeatherCache, String>>>,
    fail_streak: usize,
    next_retry_at: Option<Instant>,
    last_error: Option<String>,
    loaded_once: bool,
}

impl WeatherRuntime {
    const fn new() -> Self {
        Self {
            cfg: None, cache: None, in_flight: false, rx: None,
            fail_streak: 0, next_retry_at: None, last_error: None, loaded_once: false,
        }
    }
}

thread_local! {
    static STATE: RefCell<WeatherRuntime> = const { RefCell::new(WeatherRuntime::new()) };
}

pub(crate) fn now_utc_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn curl_https(url: &str) -> Result<String, String> {
    let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\curl.exe");
    let out = Command::new(curl)
        .args(["-fsSLg", "--max-redirs", "0", "--max-time", "8", "--proto", "=https", url])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("curl exit {:?}", out.status.code()));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

pub(crate) fn parse_geocoding(payload: &str) -> Result<Vec<WeatherConfig>, String> {
    let root = weather_json::parse(payload).ok_or_else(|| "invalid geocoding JSON".to_string())?;
    let Some(arr) = root.get("results").and_then(Json::as_arr) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len().min(8));
    for item in arr.iter().take(8) {
        let Some(city) = item.get("name").and_then(Json::as_str) else { continue };
        let (Some(lat), Some(lon)) = (item.get("latitude").and_then(Json::as_f64), item.get("longitude").and_then(Json::as_f64)) else { continue };
        let region = item.get("admin1").and_then(Json::as_str).unwrap_or("").to_string();
        let country = item.get("country").and_then(Json::as_str).unwrap_or("").to_string();
        out.push(WeatherConfig { city: city.to_string(), region, country, lat, lon });
    }
    Ok(out)
}

pub(crate) fn parse_forecast(payload: &str, fetched_utc_ms: u64) -> Result<WeatherCache, String> {
    let root = weather_json::parse(payload).ok_or_else(|| "invalid forecast JSON".to_string())?;
    let cur = root.get("current").ok_or_else(|| "missing current weather".to_string())?;
    let temp_c = cur.get("temperature_2m").and_then(Json::as_f64).ok_or_else(|| "missing temperature".to_string())? as f32;
    let code = cur.get("weather_code").and_then(Json::as_f64).unwrap_or(0.0).max(0.0) as u16;
    let cur_time = cur.get("time").and_then(Json::as_str);

    let daily_obj = root.get("daily");
    let d_times = daily_obj.and_then(|d| d.get("time")).and_then(Json::as_arr).unwrap_or(&[]);
    let d_codes = daily_obj.and_then(|d| d.get("weather_code")).and_then(Json::as_arr).unwrap_or(&[]);
    let d_max = daily_obj.and_then(|d| d.get("temperature_2m_max")).and_then(Json::as_arr).unwrap_or(&[]);
    let d_min = daily_obj.and_then(|d| d.get("temperature_2m_min")).and_then(Json::as_arr).unwrap_or(&[]);
    let mut daily = Vec::new();
    for i in 0..d_times.len().min(5) {
        let label = d_times[i].as_str().unwrap_or("").to_string();
        let (Some(lo), Some(hi)) = (d_min.get(i).and_then(Json::as_f64), d_max.get(i).and_then(Json::as_f64)) else { continue };
        let c = d_codes.get(i).and_then(Json::as_f64).unwrap_or(0.0).max(0.0) as u16;
        daily.push(DailyPoint { day_label: label, code: c, min_c: lo as f32, max_c: hi as f32 });
    }
    let min_c = daily.first().map(|d| d.min_c).unwrap_or(temp_c);
    let max_c = daily.first().map(|d| d.max_c).unwrap_or(temp_c);

    let hourly_obj = root.get("hourly");
    let h_times = hourly_obj.and_then(|h| h.get("time")).and_then(Json::as_arr).unwrap_or(&[]);
    let h_temps = hourly_obj.and_then(|h| h.get("temperature_2m")).and_then(Json::as_arr).unwrap_or(&[]);
    let h_codes = hourly_obj.and_then(|h| h.get("weather_code")).and_then(Json::as_arr).unwrap_or(&[]);
    let start = weather_fmt::find_hourly_start(h_times, cur_time);
    let mut hourly = Vec::new();
    for i in start..h_times.len().min(start + 6) {
        let label = h_times[i].as_str().and_then(|s| s.split('T').nth(1)).unwrap_or("").to_string();
        let Some(t) = h_temps.get(i).and_then(Json::as_f64) else { continue };
        let c = h_codes.get(i).and_then(Json::as_f64).unwrap_or(0.0).max(0.0) as u16;
        hourly.push(HourlyPoint { hour_label: label, temp_c: t as f32, code: c });
    }
    Ok(WeatherCache { fetched_utc_ms, temp_c, code, min_c, max_c, hourly, daily })
}

/// Searches cities via Open-Meteo geocoding (synchronous; call from worker thread or via `search_cities_async`).
pub(crate) fn search_cities(query: &str) -> Result<Vec<WeatherConfig>, String> {
    if query.trim().is_empty() { return Ok(Vec::new()); }
    parse_geocoding(&curl_https(&weather_fmt::geocoding_url(query, winrust_common::lang()))?)
}

/// Asynchronous wrapper for `editor-m3`'s city picker dialog.
pub(crate) fn search_cities_async(query: String, cb: impl FnOnce(Result<Vec<WeatherConfig>, String>) + Send + 'static) {
    std::thread::spawn(move || cb(search_cities(&query)));
}

pub(crate) fn reload_from_disk() {
    let cfg = load_weather_config().ok().flatten();
    let cache = load_weather_cache().ok().flatten();
    STATE.with_borrow_mut(|s| {
        s.cfg = cfg;
        s.cache = cache;
        s.loaded_once = true;
        s.fail_streak = 0;
        s.next_retry_at = None;
        s.last_error = None;
    });
}

/// Polls completed fetches and triggers a background refresh when TTL expired (or `force` retry).
pub(crate) fn poll_and_refresh(force: bool) -> bool {
    let mut updated = false;
    STATE.with_borrow_mut(|s| {
        if !s.loaded_once {
            s.cfg = load_weather_config().ok().flatten();
            s.cache = load_weather_cache().ok().flatten();
            s.loaded_once = true;
        }
        if let Some(rx) = s.rx.as_ref() {
            if let Ok(res) = rx.try_recv() {
                s.in_flight = false;
                s.rx = None;
                match res {
                    Ok(cache) => {
                        let _ = save_weather_cache(&cache);
                        s.cache = Some(cache);
                        s.fail_streak = 0;
                        s.next_retry_at = None;
                        s.last_error = None;
                        updated = true;
                    }
                    Err(err) => {
                        let delay = BACKOFF_SECS[s.fail_streak.min(BACKOFF_SECS.len() - 1)];
                        s.fail_streak = s.fail_streak.saturating_add(1);
                        s.next_retry_at = Some(Instant::now() + Duration::from_secs(delay));
                        s.last_error = Some(err);
                        updated = true;
                    }
                }
            }
        }
        let Some(cfg) = s.cfg.clone() else { return; };
        if s.in_flight { return; }
        let now = now_utc_ms();
        let cache_stale = s.cache.as_ref().is_none_or(|c| now.saturating_sub(c.fetched_utc_ms) >= CACHE_TTL_MS);
        let backoff_ok = force || s.next_retry_at.is_none_or(|t| Instant::now() >= t);
        if (force || cache_stale) && backoff_ok {
            let (tx, rx) = mpsc::channel();
            s.in_flight = true;
            s.rx = Some(rx);
            std::thread::spawn(move || {
                let url = format!(
                    "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code&hourly=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5",
                    cfg.lat, cfg.lon
                );
                let res = curl_https(&url).and_then(|body| parse_forecast(&body, now_utc_ms()));
                let _ = tx.send(res);
            });
        }
    });
    updated
}

pub(crate) fn snapshot() -> (Option<WeatherConfig>, Option<WeatherCache>, WeatherFreshness, Option<String>) {
    STATE.with_borrow(|s| {
        let f = weather_freshness(s.cfg.as_ref(), s.cache.as_ref(), now_utc_ms());
        (s.cfg.clone(), s.cache.clone(), f, s.last_error.clone())
    })
}

pub(crate) fn weather_label(code: u16) -> &'static str {
    match code {
        0 => t!("Ясно", "Clear", tw: "晴朗"),
        1..=3 => t!("Облачно", "Cloudy", tw: "多雲"),
        45 | 48 => t!("Туман", "Fog", tw: "有霧"),
        51..=67 | 80..=82 => t!("Дождь", "Rain", tw: "降雨"),
        71..=77 | 85 | 86 => t!("Снег", "Snow", tw: "降雪"),
        95..=99 => t!("Гроза", "Storm", tw: "雷雨"),
        _ => t!("Погода", "Weather", tw: "天氣"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::Lang;

    #[test]
    fn parses_open_meteo_geocoding_and_forecast_payloads() {
        let geo = r#"{"results":[{"name":"Berlin","latitude":52.52,"longitude":13.41,"admin1":"Berlin","country":"Germany"}]}"#;
        let cities = parse_geocoding(geo).unwrap();
        assert_eq!(cities.len(), 1);
        assert_eq!(cities[0].city, "Berlin");
        assert!((cities[0].lat - 52.52).abs() < 0.001);

        let fc = r#"{
            "current":{"temperature_2m":14.3,"weather_code":2},
            "hourly":{"time":["2026-12-27T12:00","2026-12-27T13:00"],"temperature_2m":[14.0,15.5],"weather_code":[2,1]},
            "daily":{"time":["2026-12-27","2026-12-28"],"weather_code":[2,61],"temperature_2m_min":[8.0,6.5],"temperature_2m_max":[16.0,11.0]}
        }"#;
        let cache = parse_forecast(fc, 123_456).unwrap();
        assert_eq!(cache.code, 2);
        assert_eq!(cache.hourly.len(), 2);
        assert_eq!(cache.hourly[0].hour_label, "12:00");
        assert_eq!(cache.daily.len(), 2);
        assert_eq!(cache.daily[0].day_label, "2026-12-27");
    }

    #[test]
    fn geocoding_url_includes_language_param() {
        let ru = weather_fmt::geocoding_url("Рязань", Lang::Ru);
        assert!(ru.contains("&language=ru"), "url={ru}");
        let en = weather_fmt::geocoding_url("Ryazan", Lang::En);
        assert!(en.contains("&language=en"), "url={en}");
        assert!(weather_fmt::geocoding_url("Berlin", Lang::ZhTw).contains("&language=zh"));
    }

    #[test]
    fn b05_current_time_1955_slices_6_hours_across_midnight() {
        let fc = r#"{
            "current":{"time":"2026-12-27T19:55","temperature_2m":-3.2,"weather_code":3},
            "hourly":{
                "time":["2026-12-27T18:00","2026-12-27T19:00","2026-12-27T20:00","2026-12-27T21:00","2026-12-27T22:00","2026-12-27T23:00","2026-12-28T00:00","2026-12-28T01:00"],
                "temperature_2m":[-2,-3,-3,-3,-2,-2,-3,-4],
                "weather_code":[3,3,3,3,3,3,3,3]
            },
            "daily":{
                "time":["2026-12-27","2026-12-28","2026-12-29","2026-12-30","2026-12-31"],
                "weather_code":[3,3,71,2,0],
                "temperature_2m_min":[-4,-3,-3,-2,-1],
                "temperature_2m_max":[-2,-2,1,0,0]
            }
        }"#;
        let cache = parse_forecast(fc, 1).unwrap();
        assert_eq!(cache.hourly.len(), 6);
        let ru_hours: Vec<String> = cache.hourly.iter().enumerate().map(|(i, h)| weather_fmt::format_hour_label_in(i, &h.hour_label, Lang::Ru)).collect();
        assert_eq!(ru_hours, vec!["Сейчас", "20ч", "21ч", "22ч", "23ч", "00ч"]);
        let ru_days: Vec<String> = cache.daily.iter().enumerate().map(|(i, d)| weather_fmt::format_daily_label_in(i, &d.day_label, Lang::Ru)).collect();
        assert_eq!(ru_days, vec!["Сегодня", "Пн", "Вт", "Ср", "Чт"]);
        assert_eq!(weather_fmt::format_daily_label_in(1, "12-28", Lang::Ru), "12-28");
    }

    #[test]
    fn rejects_malformed_or_incomplete_weather_payloads() {
        assert!(parse_geocoding("{bad json").is_err());
        assert!(parse_geocoding("{}").unwrap().is_empty());
        assert!(parse_forecast("not json", 0).is_err());
        assert!(parse_forecast(r#"{"current":{"weather_code":1}}"#, 0).is_err());
    }
}
