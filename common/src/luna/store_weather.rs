//! Weather location config, forecast cache, and freshness classification (no fake data, B10).
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::schema_widget::{escape_val, unescape_val};

const CONFIG_FILE: &str = "weather-config.txt";
const CACHE_FILE: &str = "weather-cache.txt";
const ONE_HOUR_MS: u64 = 3_600_000;
const ONE_DAY_MS: u64 = 86_400_000;

#[derive(Clone, Debug, PartialEq)]
pub struct WeatherConfig {
    pub city: String,
    pub region: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HourlyPoint {
    pub hour_label: String,
    pub temp_c: f32,
    pub code: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DailyPoint {
    pub day_label: String,
    pub code: u16,
    pub min_c: f32,
    pub max_c: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeatherCache {
    pub fetched_utc_ms: u64,
    pub temp_c: f32,
    pub code: u16,
    pub min_c: f32,
    pub max_c: f32,
    pub hourly: Vec<HourlyPoint>,
    pub daily: Vec<DailyPoint>,
    pub wind_kmh: f32,
    pub wind_deg: u16,
    pub humidity_pct: u8,
    pub dew_point_c: f32,
    pub pressure_hpa: u16,
    pub pressure_rising: i8,
    pub sunrise: String,
    pub sunset: String,
    pub precip_today_mm: f32,
    pub uv_index: f32,
    pub uv_tomorrow: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherFreshness {
    Unconfigured,
    Fresh,
    Stale,
    Expired,
}

pub fn weather_freshness(cfg: Option<&WeatherConfig>, cache: Option<&WeatherCache>, now_utc_ms: u64) -> WeatherFreshness {
    if cfg.is_none() { return WeatherFreshness::Unconfigured; }
    let Some(c) = cache else { return WeatherFreshness::Expired; };
    let age = now_utc_ms.saturating_sub(c.fetched_utc_ms);
    if age < ONE_HOUR_MS { WeatherFreshness::Fresh }
    else if age < ONE_DAY_MS { WeatherFreshness::Stale }
    else { WeatherFreshness::Expired }
}

pub fn load_weather_config_in(d: &Path) -> io::Result<Option<WeatherConfig>> {
    let text = match std::fs::read_to_string(d.join(CONFIG_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let (mut city, mut region, mut country) = (String::new(), String::new(), String::new());
    let (mut lat, mut lon) = (None, None);
    for raw in text.lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        match k.trim() {
            "city" => city = unescape_val(v.trim()),
            "region" => region = unescape_val(v.trim()),
            "country" => country = unescape_val(v.trim()),
            "lat" => lat = v.trim().parse().ok(),
            "lon" => lon = v.trim().parse().ok(),
            _ => {}
        }
    }
    Ok(match (lat, lon) {
        (Some(lat), Some(lon)) if !city.is_empty() => Some(WeatherConfig { city, region, country, lat, lon }),
        _ => None,
    })
}

pub fn save_weather_config_in(d: &Path, cfg: &WeatherConfig) -> io::Result<()> {
    let text = format!(
        "city={}\nregion={}\ncountry={}\nlat={}\nlon={}\n",
        escape_val(&cfg.city), escape_val(&cfg.region), escape_val(&cfg.country), cfg.lat, cfg.lon,
    );
    write_atomic_bytes(&d.join(CONFIG_FILE), text.as_bytes())
}

pub fn load_weather_cache_in(d: &Path) -> io::Result<Option<WeatherCache>> {
    let text = match std::fs::read_to_string(d.join(CACHE_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let (mut fetched, mut temp, mut code, mut min_c, mut max_c) = (None, None, None, None, None);
    let (mut hourly, mut daily) = (Vec::new(), Vec::new());
    let mut ext = WeatherCache::default();
    for raw in text.lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        let val = v.trim();
        match k.trim() {
            "fetched_utc_ms" => fetched = val.parse().ok(),
            "temp_c" => temp = val.parse().ok(),
            "code" => code = val.parse().ok(),
            "min_c" => min_c = val.parse().ok(),
            "max_c" => max_c = val.parse().ok(),
            "wind_kmh" => ext.wind_kmh = val.parse().unwrap_or(0.0),
            "wind_deg" => ext.wind_deg = val.parse::<u16>().unwrap_or(0).min(360),
            "humidity_pct" => ext.humidity_pct = val.parse::<u8>().unwrap_or(0).min(100),
            "dew_point_c" => ext.dew_point_c = val.parse().unwrap_or(0.0),
            "pressure_hpa" => ext.pressure_hpa = val.parse().unwrap_or(0),
            "pressure_rising" => ext.pressure_rising = val.parse::<i8>().unwrap_or(0).clamp(-1, 1),
            "sunrise" => ext.sunrise = unescape_val(val),
            "sunset" => ext.sunset = unescape_val(val),
            "precip_today_mm" => ext.precip_today_mm = val.parse().unwrap_or(0.0),
            "uv_index" => ext.uv_index = val.parse().unwrap_or(0.0),
            "uv_tomorrow" => ext.uv_tomorrow = val.parse().unwrap_or(0.0),
            "h" => {
                let p: Vec<&str> = v.split('\t').collect();
                if p.len() == 3 {
                    if let (Ok(t), Ok(c)) = (p[1].parse(), p[2].parse()) {
                        hourly.push(HourlyPoint { hour_label: unescape_val(p[0]), temp_c: t, code: c });
                    }
                }
            }
            "d" => {
                let p: Vec<&str> = v.split('\t').collect();
                if p.len() == 4 {
                    if let (Ok(c), Ok(lo), Ok(hi)) = (p[1].parse(), p[2].parse(), p[3].parse()) {
                        daily.push(DailyPoint { day_label: unescape_val(p[0]), code: c, min_c: lo, max_c: hi });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(match (fetched, temp, code, min_c, max_c) {
        (Some(fetched_utc_ms), Some(temp_c), Some(code), Some(min_c), Some(max_c)) => {
            Some(WeatherCache { fetched_utc_ms, temp_c, code, min_c, max_c, hourly, daily, ..ext })
        }
        _ => None,
    })
}

pub fn save_weather_cache_in(d: &Path, cache: &WeatherCache) -> io::Result<()> {
    let mut out = format!(
        "fetched_utc_ms={}\ntemp_c={}\ncode={}\nmin_c={}\nmax_c={}\nwind_kmh={}\nwind_deg={}\nhumidity_pct={}\ndew_point_c={}\npressure_hpa={}\npressure_rising={}\nsunrise={}\nsunset={}\nprecip_today_mm={}\nuv_index={}\nuv_tomorrow={}\n",
        cache.fetched_utc_ms, cache.temp_c, cache.code, cache.min_c, cache.max_c,
        cache.wind_kmh, cache.wind_deg.min(360), cache.humidity_pct.min(100), cache.dew_point_c,
        cache.pressure_hpa, cache.pressure_rising.clamp(-1, 1),
        escape_val(&cache.sunrise), escape_val(&cache.sunset),
        cache.precip_today_mm, cache.uv_index, cache.uv_tomorrow,
    );
    for h in &cache.hourly {
        out.push_str(&format!("h={}\t{}\t{}\n", escape_val(&h.hour_label), h.temp_c, h.code));
    }
    for dp in &cache.daily {
        out.push_str(&format!("d={}\t{}\t{}\t{}\n", escape_val(&dp.day_label), dp.code, dp.min_c, dp.max_c));
    }
    write_atomic_bytes(&d.join(CACHE_FILE), out.as_bytes())
}

pub fn load_weather_config() -> io::Result<Option<WeatherConfig>> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    load_weather_config_in(&d)
}

pub fn save_weather_config(cfg: &WeatherConfig) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_weather_config_in(&d, cfg)
}

pub fn load_weather_cache() -> io::Result<Option<WeatherCache>> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    load_weather_cache_in(&d)
}

pub fn save_weather_cache(cache: &WeatherCache) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_weather_cache_in(&d, cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b10_weather_round_trip_and_freshness_thresholds() {
        let d = std::env::temp_dir().join(format!("winrust-luna-weather-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let cfg = WeatherConfig { city: "Moscow".into(), region: "".into(), country: "RU".into(), lat: 55.75, lon: 37.61 };
        let cache = WeatherCache {
            fetched_utc_ms: 10_000, temp_c: -2.5, code: 3, min_c: -5.0, max_c: 1.0,
            hourly: vec![HourlyPoint { hour_label: "12:00".into(), temp_c: -1.0, code: 2 }],
            daily: (0..7).map(|i| DailyPoint { day_label: format!("D{i}"), code: 3, min_c: -5.0, max_c: 1.0 }).collect(),
            wind_kmh: 14.5, wind_deg: 270, humidity_pct: 68, dew_point_c: -7.2,
            pressure_hpa: 1018, pressure_rising: 1, sunrise: "08:12".into(), sunset: "16:04".into(),
            precip_today_mm: 1.8, uv_index: 0.4, uv_tomorrow: 0.6,
        };
        assert_eq!(weather_freshness(None, None, 10_000), WeatherFreshness::Unconfigured);
        assert_eq!(weather_freshness(Some(&cfg), Some(&cache), 10_000 + ONE_HOUR_MS - 1), WeatherFreshness::Fresh);
        assert_eq!(weather_freshness(Some(&cfg), Some(&cache), 10_000 + ONE_HOUR_MS), WeatherFreshness::Stale);
        assert_eq!(weather_freshness(Some(&cfg), Some(&cache), 10_000 + ONE_DAY_MS), WeatherFreshness::Expired);
        save_weather_config_in(&d, &cfg).unwrap();
        save_weather_cache_in(&d, &cache).unwrap();
        assert_eq!(load_weather_config_in(&d).unwrap(), Some(cfg));
        let loaded = load_weather_cache_in(&d).unwrap().unwrap();
        assert_eq!(loaded.daily.len(), 7);
        assert_eq!(loaded, cache);
        // Legacy cache without extended telemetry defaults cleanly.
        std::fs::write(d.join(CACHE_FILE), "fetched_utc_ms=5\ntemp_c=1.0\ncode=0\nmin_c=0.0\nmax_c=2.0\n").unwrap();
        let legacy = load_weather_cache_in(&d).unwrap().unwrap();
        assert_eq!((legacy.humidity_pct, legacy.pressure_hpa, legacy.pressure_rising, legacy.sunrise.as_str()), (0, 0, 0, ""));
        let _ = std::fs::remove_dir_all(&d);
    }
}
