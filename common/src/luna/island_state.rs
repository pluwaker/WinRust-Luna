//! Shared Island Pro state: timer HUD snapshot, RU/EN reminders, and drag-and-drop shelf.
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::schema_widget::{escape_val, is_safe_id, unescape_val};

const TIMER_HUD_FILE: &str = "timer_hud.txt";
const REMINDERS_FILE: &str = "reminders.txt";
const SHELF_FILE: &str = "shelf.txt";
const DAY_MS: u64 = 86_400_000;
pub const DEFAULT_SNOOZE_MS: u64 = 600_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimerHudSnapshot {
    pub label: String,
    pub remain_secs: u64,
    pub total_secs: u64,
    pub running: bool,
    pub updated_utc_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReminderItem {
    pub id: String,
    pub text: String,
    pub due_utc_ms: u64,
    pub repeat_daily: bool,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfItem {
    pub path: String,
    pub added_utc_ms: u64,
}

pub fn is_safe_shelf_path(p: &str) -> bool {
    !p.trim().is_empty() && !p.bytes().any(|b| b < 0x20 || b == 0x7F)
}

pub fn load_timer_hud_in(d: &Path) -> Option<TimerHudSnapshot> {
    let text = std::fs::read_to_string(d.join(TIMER_HUD_FILE)).ok()?;
    let mut s = TimerHudSnapshot::default();
    let mut saw_any = false;
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        saw_any = true;
        match k.trim() {
            "label" => s.label = unescape_val(v.trim()),
            "remain_secs" => s.remain_secs = v.trim().parse().unwrap_or(0),
            "total_secs" => s.total_secs = v.trim().parse().unwrap_or(0),
            "running" => s.running = matches!(v.trim(), "1" | "true"),
            "updated_utc_ms" => s.updated_utc_ms = v.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    saw_any.then_some(s)
}

pub fn save_timer_hud_in(d: &Path, snap: &TimerHudSnapshot) -> io::Result<()> {
    let text = format!(
        "label={}\nremain_secs={}\ntotal_secs={}\nrunning={}\nupdated_utc_ms={}\n",
        escape_val(&snap.label), snap.remain_secs, snap.total_secs, u8::from(snap.running), snap.updated_utc_ms,
    );
    write_atomic_bytes(&d.join(TIMER_HUD_FILE), text.as_bytes())
}

pub fn load_reminders_in(d: &Path) -> Vec<ReminderItem> {
    let Ok(text) = std::fs::read_to_string(d.join(REMINDERS_FILE)) else { return Vec::new(); };
    let mut out = Vec::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let p: Vec<&str> = raw.split('\t').collect();
        if p.len() < 5 { continue; }
        let id = unescape_val(p[0].trim());
        if !is_safe_id(&id) { continue; }
        let Ok(due_utc_ms) = p[2].trim().parse::<u64>() else { continue; };
        let repeat_daily = matches!(p[3].trim(), "1" | "true");
        let done = matches!(p[4].trim(), "1" | "true");
        out.push(ReminderItem { id, text: unescape_val(p[1]), due_utc_ms, repeat_daily, done });
    }
    out
}

pub fn save_reminders_in(d: &Path, items: &[ReminderItem]) -> io::Result<()> {
    let mut out = String::new();
    for it in items {
        if !is_safe_id(&it.id) { continue; }
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            escape_val(&it.id), escape_val(&it.text), it.due_utc_ms, u8::from(it.repeat_daily), u8::from(it.done),
        ));
    }
    write_atomic_bytes(&d.join(REMINDERS_FILE), out.as_bytes())
}

pub fn snooze_reminder_in(d: &Path, id: &str, delta_ms: u64) -> io::Result<bool> {
    let mut items = load_reminders_in(d);
    let Some(it) = items.iter_mut().find(|r| r.id == id) else { return Ok(false); };
    it.due_utc_ms = it.due_utc_ms.saturating_add(delta_ms);
    it.done = false;
    save_reminders_in(d, &items)?;
    Ok(true)
}

pub fn dismiss_reminder_in(d: &Path, id: &str) -> io::Result<bool> {
    let mut items = load_reminders_in(d);
    let Some(it) = items.iter_mut().find(|r| r.id == id) else { return Ok(false); };
    if it.repeat_daily {
        it.due_utc_ms = it.due_utc_ms.saturating_add(DAY_MS);
        it.done = false;
    } else {
        it.done = true;
    }
    save_reminders_in(d, &items)?;
    Ok(true)
}

pub fn load_shelf_in(d: &Path) -> Vec<ShelfItem> {
    let Ok(text) = std::fs::read_to_string(d.join(SHELF_FILE)) else { return Vec::new(); };
    let mut out = Vec::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let Some((ts, path_raw)) = raw.split_once('\t') else { continue };
        let Ok(added_utc_ms) = ts.trim().parse::<u64>() else { continue; };
        let path = unescape_val(path_raw);
        if is_safe_shelf_path(&path) { out.push(ShelfItem { path, added_utc_ms }); }
    }
    out
}

pub fn save_shelf_in(d: &Path, items: &[ShelfItem]) -> io::Result<()> {
    let mut out = String::new();
    for it in items {
        if !is_safe_shelf_path(&it.path) { continue; }
        out.push_str(&format!("{}\t{}\n", it.added_utc_ms, escape_val(&it.path)));
    }
    write_atomic_bytes(&d.join(SHELF_FILE), out.as_bytes())
}

fn parse_hhmm(tok: &str) -> Option<(u64, u64)> {
    let (h_s, m_s) = match tok.split_once(':') {
        Some((h, m)) => (h, m),
        None => (tok, "0"),
    };
    let h: u64 = h_s.parse().ok()?;
    let m: u64 = m_s.parse().ok()?;
    (h < 24 && m < 60).then_some((h, m))
}

fn unit_ms(unit: &str) -> Option<u64> {
    match unit {
        "с" | "сек" | "секунд" | "секунду" | "секунды" | "s" | "sec" | "secs" | "second" | "seconds" => Some(1_000),
        "м" | "мин" | "минут" | "минуту" | "минуты" | "min" | "mins" | "minute" | "minutes" => Some(60_000),
        "ч" | "час" | "часа" | "часов" | "h" | "hr" | "hrs" | "hour" | "hours" => Some(3_600_000),
        _ => None,
    }
}

fn strip_prefix_words<'a>(tokens: &'a [&'a str], prefix: &[&str]) -> Option<&'a [&'a str]> {
    if tokens.len() < prefix.len() { return None; }
    for (t, p) in tokens.iter().zip(prefix.iter()) {
        if t.to_lowercase() != *p { return None; }
    }
    Some(&tokens[prefix.len()..])
}

/// Parses natural RU/EN reminder phrases into a `ReminderItem` using UTC day boundaries.
pub fn parse_reminder_phrase(phrase: &str, now_utc_ms: u64) -> Option<ReminderItem> {
    let tokens: Vec<&str> = phrase.split_whitespace().collect();
    if tokens.is_empty() { return None; }
    let make = |due_utc_ms: u64, repeat_daily: bool, rest: &[&str]| -> Option<ReminderItem> {
        let text = rest.join(" ").trim().to_string();
        if text.is_empty() { return None; }
        Some(ReminderItem { id: format!("rem-{due_utc_ms}"), text, due_utc_ms, repeat_daily, done: false })
    };
    if let Some(rest) = strip_prefix_words(&tokens, &["через"]).or_else(|| strip_prefix_words(&tokens, &["in"])) {
        if rest.len() >= 3 {
            let n: u64 = rest[0].parse().ok()?;
            let mult = unit_ms(&rest[1].to_lowercase())?;
            return make(now_utc_ms.saturating_add(n.saturating_mul(mult)), false, &rest[2..]);
        }
    }
    if let Some(rest) = strip_prefix_words(&tokens, &["завтра", "в"]).or_else(|| strip_prefix_words(&tokens, &["tomorrow", "at"])) {
        if rest.len() >= 2 {
            let (h, m) = parse_hhmm(rest[0])?;
            let day_start = (now_utc_ms / DAY_MS + 1).saturating_mul(DAY_MS);
            return make(day_start + h * 3_600_000 + m * 60_000, false, &rest[1..]);
        }
    }
    let daily = strip_prefix_words(&tokens, &["каждый", "день", "в"])
        .or_else(|| strip_prefix_words(&tokens, &["every", "day", "at"]))
        .or_else(|| strip_prefix_words(&tokens, &["daily", "at"]));
    if let Some(rest) = daily {
        if rest.len() >= 2 {
            let (h, m) = parse_hhmm(rest[0])?;
            let today_due = (now_utc_ms / DAY_MS).saturating_mul(DAY_MS) + h * 3_600_000 + m * 60_000;
            let due = if today_due > now_utc_ms { today_due } else { today_due.saturating_add(DAY_MS) };
            return make(due, true, &rest[1..]);
        }
    }
    None
}

pub fn load_timer_hud() -> Option<TimerHudSnapshot> { super::dir().and_then(|d| load_timer_hud_in(&d)) }
pub fn save_timer_hud(s: &TimerHudSnapshot) -> io::Result<()> {
    save_timer_hud_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, s)
}
pub fn load_reminders() -> Vec<ReminderItem> { super::dir().map(|d| load_reminders_in(&d)).unwrap_or_default() }
pub fn save_reminders(items: &[ReminderItem]) -> io::Result<()> {
    save_reminders_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, items)
}
pub fn snooze_reminder(id: &str, delta_ms: u64) -> io::Result<bool> {
    snooze_reminder_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id, delta_ms)
}
pub fn dismiss_reminder(id: &str) -> io::Result<bool> {
    dismiss_reminder_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id)
}
pub fn load_shelf() -> Vec<ShelfItem> { super::dir().map(|d| load_shelf_in(&d)).unwrap_or_default() }
pub fn save_shelf(items: &[ShelfItem]) -> io::Result<()> {
    save_shelf_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_hud_reminders_and_shelf_round_trip() {
        let d = std::env::temp_dir().join(format!("winrust-luna-island-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);

        let hud = TimerHudSnapshot { label: "Focus\t1".into(), remain_secs: 120, total_secs: 300, running: true, updated_utc_ms: 42 };
        save_timer_hud_in(&d, &hud).unwrap();
        assert_eq!(load_timer_hud_in(&d), Some(hud));

        let rem1 = parse_reminder_phrase("через 20 минут выключить плиту", 1_000_000).unwrap();
        let rem2 = parse_reminder_phrase("каждый день в 23:00 таблетки", 10 * 3_600_000).unwrap();
        save_reminders_in(&d, &[rem1.clone(), rem2.clone()]).unwrap();
        assert!(snooze_reminder_in(&d, &rem1.id, DEFAULT_SNOOZE_MS).unwrap());
        assert!(dismiss_reminder_in(&d, &rem2.id).unwrap());
        let loaded = load_reminders_in(&d);
        assert_eq!(loaded[0].due_utc_ms, rem1.due_utc_ms + DEFAULT_SNOOZE_MS);
        assert_eq!((loaded[1].due_utc_ms, loaded[1].done), (rem2.due_utc_ms + DAY_MS, false));
        assert!(dismiss_reminder_in(&d, &rem1.id).unwrap());
        assert!(load_reminders_in(&d)[0].done);

        let good = ShelfItem { path: r"C:\Users\me\doc.pdf".into(), added_utc_ms: 99 };
        let bad = ShelfItem { path: "bad\0path".into(), added_utc_ms: 100 };
        save_shelf_in(&d, &[good.clone(), bad]).unwrap();
        assert_eq!(load_shelf_in(&d), vec![good]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reminder_phrases_parse_ru_and_en() {
        let now = 12 * 3_600_000; // Day 0, 12:00 UTC
        let r1 = parse_reminder_phrase("через 20 минут выключить плиту", now).unwrap();
        assert_eq!((r1.text.as_str(), r1.due_utc_ms, r1.repeat_daily), ("выключить плиту", now + 20 * 60_000, false));
        let r2 = parse_reminder_phrase("завтра в 9 позвонить маме", now).unwrap();
        assert_eq!((r2.text.as_str(), r2.due_utc_ms, r2.repeat_daily), ("позвонить маме", DAY_MS + 9 * 3_600_000, false));
        let r3 = parse_reminder_phrase("каждый день в 23:00 таблетки", now).unwrap();
        assert_eq!((r3.text.as_str(), r3.due_utc_ms, r3.repeat_daily), ("таблетки", 23 * 3_600_000, true));
        let r4 = parse_reminder_phrase("in 10 min tea", now).unwrap();
        assert_eq!((r4.text.as_str(), r4.due_utc_ms, r4.repeat_daily), ("tea", now + 10 * 60_000, false));
        assert!(parse_reminder_phrase("tomorrow at 25:00 nope", now).is_none());
        assert!(parse_reminder_phrase("in 5 min", now).is_none());
        assert!(parse_reminder_phrase("random words", now).is_none());
    }
}
