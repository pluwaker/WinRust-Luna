//! Multi-timer persistence & once-per-run completion notifications (`%APPDATA%\WinRust\luna\timers.txt`).
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::schema_widget::is_safe_id;

const TIMERS_FILE: &str = "timers.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimerState {
    pub id: String,
    pub duration_secs: u32,
    pub remaining_ms: u64,
    pub running: bool,
    pub deadline_utc_ms: u64,
    pub run_id: u64,
    pub notified_run_id: u64,
}

impl TimerState {
    pub fn effective_remaining_ms(&self, now_utc_ms: u64) -> u64 {
        let cap = self.duration_secs as u64 * 1000;
        let rem = if self.running { self.deadline_utc_ms.saturating_sub(now_utc_ms) } else { self.remaining_ms };
        rem.min(cap)
    }

    /// Marks the timer finished and returns `Some(run_id)` strictly once per `(id, run_id)` across sleep/restart (B08).
    pub fn take_due_notification(&mut self, now_utc_ms: u64) -> Option<u64> {
        if !self.running || now_utc_ms < self.deadline_utc_ms { return None; }
        self.running = false;
        self.remaining_ms = 0;
        if self.notified_run_id == self.run_id { return None; }
        self.notified_run_id = self.run_id;
        Some(self.run_id)
    }
}

pub fn load_timers_in(d: &Path) -> io::Result<Vec<TimerState>> {
    let text = match std::fs::read_to_string(d.join(TIMERS_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 7 || !is_safe_id(p[0]) { continue; }
        let (Ok(duration_secs), Ok(remaining_ms), Ok(deadline_utc_ms), Ok(run_id), Ok(notified_run_id)) = (
            p[1].parse(), p[2].parse(), p[4].parse(), p[5].parse(), p[6].parse(),
        ) else { continue };
        out.push(TimerState {
            id: p[0].to_string(),
            duration_secs,
            remaining_ms,
            running: p[3] == "1",
            deadline_utc_ms,
            run_id,
            notified_run_id,
        });
    }
    Ok(out)
}

pub fn save_timers_in(d: &Path, timers: &[TimerState]) -> io::Result<()> {
    let mut out = String::new();
    for t in timers {
        if !is_safe_id(&t.id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid timer id"));
        }
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            t.id, t.duration_secs, t.remaining_ms, u8::from(t.running),
            t.deadline_utc_ms, t.run_id, t.notified_run_id,
        ));
    }
    write_atomic_bytes(&d.join(TIMERS_FILE), out.as_bytes())
}

pub fn load_timers() -> io::Result<Vec<TimerState>> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    load_timers_in(&d)
}

pub fn save_timers(timers: &[TimerState]) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_timers_in(&d, timers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b08_timer_notification_fires_once_across_sleep_and_restart() {
        let d = std::env::temp_dir().join(format!("winrust-luna-timers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut t = TimerState {
            id: "timer-main".into(), duration_secs: 60, remaining_ms: 60_000,
            running: true, deadline_utc_ms: 100_000, run_id: 3, notified_run_id: 2,
        };
        assert_eq!(t.effective_remaining_ms(10_000), 60_000); // clamped to duration*1000
        assert_eq!(t.effective_remaining_ms(80_000), 20_000);
        assert_eq!(t.take_due_notification(99_999), None);
        assert_eq!(t.take_due_notification(150_000), Some(3));
        assert_eq!(t.take_due_notification(160_000), None);
        save_timers_in(&d, &[t.clone()]).unwrap();
        let mut loaded = load_timers_in(&d).unwrap();
        assert_eq!(loaded, vec![t]);
        assert_eq!(loaded[0].take_due_notification(200_000), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
