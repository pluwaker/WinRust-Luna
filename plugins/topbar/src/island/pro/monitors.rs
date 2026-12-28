//! Lightweight live monitors for Island Pro collapsed pill states (gated by `island_monitors`, paused in fullscreen).

use super::super::*;
use super::monitors_scan as scan;
use std::collections::HashMap;
use std::path::PathBuf;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use winrust_common::luna::island_state::{self, ReminderItem, TimerHudSnapshot};
use winrust_common::luna::store::{self, WeatherCache, WeatherConfig};

#[cfg(test)]
pub(super) use scan::parse_steam_acf;

#[derive(Clone, Debug, Default)]
pub(super) struct DownloadInfo {
    pub(super) name: String,
    pub(super) pct: u8, // 0..=100
    pub(super) mb_s: f32,
    pub(super) steam: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MonitorSnapshot {
    pub(super) download: Option<DownloadInfo>,
    pub(super) mic_in_use: bool,
    pub(super) cam_in_use: bool,
    pub(super) caps_on: bool,
    pub(super) layout: String,
    pub(super) obs_rec: bool,
    pub(super) rec_secs: u64,
    pub(super) headset_name: String,
    pub(super) headset_pct: Option<u8>,
    pub(super) cpu_pct: u32,
    pub(super) ram_pct: u32,
    pub(super) gpu_pct: u32,
    pub(super) down_bps: u64,
    pub(super) up_bps: u64,
    pub(super) copied_until: u64,
    pub(super) timer: Option<TimerHudSnapshot>,
    pub(super) reminder: Option<ReminderItem>,
    pub(super) notif_text: String,
    pub(super) agent_text: Option<String>,
    pub(super) lyric_line: Option<String>,
    pub(super) weather_cfg: Option<WeatherConfig>,
    pub(super) weather: Option<WeatherCache>,
}

/// Which collapsed pill state takes priority right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PillKind {
    Copied,
    Reminder,
    Rec,
    Download,
    Timer,
    Music,
    Agent,
    Notif,
    Headset,
    Privacy,
    Caps,
    Idle,
    Hidden,
}

#[derive(Default)]
pub(super) struct MonitorState {
    pub(super) snap: MonitorSnapshot,
    last_slow_ms: u64,
    last_fast_ms: u64,
    last_clip_seq: u32,
    last_sizes: HashMap<PathBuf, (u64, u64)>,
    rec_started_ms: u64,
    weather_loaded_ms: u64,
}

thread_local! {
    static MON: RefCell<MonitorState> = RefCell::new(MonitorState::default());
}

pub(super) fn snapshot() -> MonitorSnapshot { MON.with_borrow(|m| m.snap.clone()) }

pub(super) fn pick_pill(s: &MonitorSnapshot, now_ms: u64, playing: bool, idle_enabled: bool) -> PillKind {
    if now_ms < s.copied_until { return PillKind::Copied; }
    if s.reminder.is_some() { return PillKind::Reminder; }
    if s.obs_rec { return PillKind::Rec; }
    if s.download.is_some() { return PillKind::Download; }
    if s.timer.as_ref().is_some_and(|t| t.running && t.remain_secs > 0) { return PillKind::Timer; }
    if playing { return PillKind::Music; }
    if s.agent_text.is_some() { return PillKind::Agent; }
    if !s.notif_text.is_empty() { return PillKind::Notif; }
    if s.headset_pct.is_some() { return PillKind::Headset; }
    if s.mic_in_use || s.cam_in_use { return PillKind::Privacy; }
    if s.caps_on { return PillKind::Caps; }
    if idle_enabled { PillKind::Idle } else { PillKind::Hidden }
}

/// Polls lightweight signals at most once per interval; does zero work while fullscreen or disabled.
pub(super) unsafe fn poll(now_ms: u64, fs: bool) {
    if fs || !crate::luna::media_source::island_monitors() {
        return;
    }
    let wall = crate::quick::wall_ms();
    MON.with_borrow_mut(|m| {
        if now_ms.saturating_sub(m.last_fast_ms) >= 250 {
            m.last_fast_ms = now_ms;
            m.snap.caps_on = (GetKeyState(VK_CAPITAL as i32) & 1) != 0;
            m.snap.layout = active_layout_code();
            let seq = crate::hist::pro_seq();
            if m.last_clip_seq != 0 && seq != m.last_clip_seq {
                m.snap.copied_until = now_ms + 1_600;
            }
            m.last_clip_seq = seq;
            m.snap.agent_text = crate::agent::status(now_ms);
            m.snap.lyric_line = media().and_then(|md| {
                if !md.playing || !luna_lyrics::is_open() { return None; }
                luna_lyrics::current_line_text(&md.track_key, pos_now(&md))
            });
            let rec_win = crate::rec::running();
            if rec_win {
                if m.rec_started_ms == 0 { m.rec_started_ms = now_ms; }
                m.snap.obs_rec = true;
                m.snap.rec_secs = now_ms.saturating_sub(m.rec_started_ms) / 1000;
            } else if !m.snap.obs_rec {
                m.rec_started_ms = 0;
                m.snap.rec_secs = 0;
            }
        }
        if now_ms.saturating_sub(m.last_slow_ms) >= 1_500 {
            m.last_slow_ms = now_ms;
            let (cpu, ram, gpu, dn, up) = crate::widgets::island_stats_snapshot();
            (m.snap.cpu_pct, m.snap.ram_pct, m.snap.gpu_pct, m.snap.down_bps, m.snap.up_bps) = (cpu, ram, gpu, dn, up);
            let procs = scan::running_process_names();
            let boot_ft = scan::boot_filetime_from(wall / 1000, now_ms);
            m.snap.mic_in_use = scan::reg_device_in_use(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone", boot_ft, &procs);
            m.snap.cam_in_use = scan::reg_device_in_use(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam", boot_ft, &procs);
            if !crate::rec::running() {
                let obs = procs.contains("obs64.exe");
                if obs && m.rec_started_ms == 0 { m.rec_started_ms = now_ms; }
                if !obs { m.rec_started_ms = 0; }
                m.snap.obs_rec = obs;
                m.snap.rec_secs = if obs { now_ms.saturating_sub(m.rec_started_ms) / 1000 } else { 0 };
            }
            m.snap.download = scan::scan_steam_downloads(&mut m.last_sizes, now_ms)
                .or_else(|| scan::scan_browser_downloads(&mut m.last_sizes, now_ms));
            m.snap.timer = island_state::load_timer_hud();
            m.snap.reminder = due_reminder(wall);
            let devs = crate::devbat::list();
            if let Some(d) = devs.first() {
                m.snap.headset_name = d.name.clone();
                m.snap.headset_pct = Some(d.pct);
            } else {
                m.snap.headset_name.clear();
                m.snap.headset_pct = None;
            }
            m.snap.notif_text = crate::notif::LIST.lock().ok().and_then(|g| g.as_ref().and_then(|v| v.first().map(|n| {
                if n.text.is_empty() { n.app.clone() } else { format!("{}: {}", n.app, n.text.lines().next().unwrap_or("")) }
            }))).unwrap_or_default();
        }
        if now_ms.saturating_sub(m.weather_loaded_ms) >= 60_000 || m.weather_loaded_ms == 0 {
            m.weather_loaded_ms = now_ms.max(1);
            m.snap.weather_cfg = store::load_weather_config().ok().flatten();
            m.snap.weather = store::load_weather_cache().ok().flatten();
        }
    });
}

pub(super) fn refresh_weather_now() {
    MON.with_borrow_mut(|m| {
        m.snap.weather_cfg = store::load_weather_config().ok().flatten();
        m.snap.weather = store::load_weather_cache().ok().flatten();
        m.weather_loaded_ms = now().max(1);
    });
}

pub(super) fn refresh_timer_and_reminders() {
    let wall = crate::quick::wall_ms();
    MON.with_borrow_mut(|m| {
        m.snap.timer = island_state::load_timer_hud();
        m.snap.reminder = due_reminder(wall);
    });
}

fn due_reminder(wall_ms: u64) -> Option<ReminderItem> {
    if let Some(r) = island_state::load_reminders().into_iter().filter(|r| !r.done && r.due_utc_ms <= wall_ms + 60_000).min_by_key(|r| r.due_utc_ms) {
        return Some(r);
    }
    let n = crate::rem::now();
    crate::rem::on_day((n.0, n.1, n.2)).into_iter().find(|r| r.at <= n && crate::rem::missed(r.at, n)).map(|r| ReminderItem {
        id: format!("bar-{}", r.text.len()),
        text: r.text,
        due_utc_ms: wall_ms,
        repeat_daily: false,
        done: false,
    })
}

fn active_layout_code() -> String {
    let lbl = crate::lang::LANG_LABEL.with_borrow(|s| s.clone());
    let s = lbl.trim();
    if !s.is_empty() && s != "—" {
        let up = s.to_uppercase();
        if up.starts_with("EN") { return "EN".into(); }
        if up.starts_with("RU") { return "RU".into(); }
        return up.chars().take(2).collect();
    }
    "EN".into()
}
