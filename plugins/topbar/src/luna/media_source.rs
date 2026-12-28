//! Cached media source preferences, live GSMTC enumeration, capability guards, and command error tracking (C01, C06).

use std::sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use winrust_common::luna::media_prefs::{self, MediaPrefs, MediaSessionInfo};

/// Confirmation window for failed media commands before the transient error auto-clears.
pub(crate) const ERROR_TTL_MS: u64 = 1_500;

/// Tracks a single transient media command error with TTL expiry.
#[derive(Debug, Default)]
pub(crate) struct ErrorTracker {
    msg: String,
    at_ms: u64,
}

impl ErrorTracker {
    pub(crate) fn record(&mut self, msg: &str, now_ms: u64) { self.msg = msg.to_string(); self.at_ms = now_ms; }
    pub(crate) fn clear(&mut self) { self.msg.clear(); self.at_ms = 0; }
    pub(crate) fn get(&mut self, now_ms: u64) -> String {
        if self.msg.is_empty() { return String::new(); }
        if now_ms.saturating_sub(self.at_ms) > ERROR_TTL_MS { self.clear(); return String::new(); }
        self.msg.clone()
    }
}

fn prefs_cache() -> &'static Mutex<Option<MediaPrefs>> {
    static CACHE: OnceLock<Mutex<Option<MediaPrefs>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn err_tracker() -> &'static Mutex<ErrorTracker> {
    static ERR: OnceLock<Mutex<ErrorTracker>> = OnceLock::new();
    ERR.get_or_init(|| Mutex::new(ErrorTracker::default()))
}

fn grace_cache() -> &'static Mutex<media_prefs::GraceWindow> {
    static GRACE: OnceLock<Mutex<media_prefs::GraceWindow>> = OnceLock::new();
    GRACE.get_or_init(|| Mutex::new(media_prefs::GraceWindow::default()))
}

/// Clears the single-shot 1500 ms grace window immediately (on explicit user pin / reload).
pub(crate) fn clear_grace() {
    if let Ok(mut g) = grace_cache().lock() { g.clear(); }
}

/// Invalidates cached `MediaPrefs` and clears grace (called on `CMD_MEDIA_PIN_SOURCE` and `CMD_RELOAD`).
pub(crate) fn invalidate_prefs() {
    if let Ok(mut g) = prefs_cache().lock() { *g = None; }
    clear_grace();
}

/// Returns cached `top_gap_dip` from `MediaPrefs` (0 flush default, 12 floating).
pub(crate) fn top_gap_dip() -> u8 { prefs().top_gap_dip }

/// Returns cached `dock_magnify` from `MediaPrefs` (default `true`).
pub(crate) fn dock_magnify() -> bool { prefs().dock_magnify }

/// Returns cached `dock_magnify_pct` from `MediaPrefs` (`100..=150`, default `125`).
pub(crate) fn dock_magnify_pct() -> u8 { prefs().dock_magnify_pct }

/// Returns cached `dock_gap_dip` from `MediaPrefs` (`0..=24`, default `14`).
pub(crate) fn dock_gap_dip() -> u8 { prefs().dock_gap_dip }

/// Returns cached `smart_guides` from `MediaPrefs` (default `true`).
#[allow(dead_code)]
pub(crate) fn smart_guides() -> bool { prefs().smart_guides }

/// Returns cached `widget_animations` from `MediaPrefs` (default `true`).
pub(crate) fn widget_animations() -> bool { prefs().widget_animations }

/// Returns cached `island_dashboard` from `MediaPrefs` (default `true`).
pub(crate) fn island_dashboard() -> bool { prefs().island_dashboard }

/// Returns cached `island_wave` from `MediaPrefs` (default `true`).
pub(crate) fn island_wave() -> bool { prefs().island_wave }

/// Returns cached `island_wave_mode` from `MediaPrefs` (default `Accent`).
pub(crate) fn island_wave_mode() -> media_prefs::WaveColorMode { prefs().island_wave_mode }

/// Returns cached `island_wave_color` as GDI COLORREF (`0x00BBGGRR`).
pub(crate) fn island_wave_color_ref() -> u32 { winrust_common::luna::tokens::colorref(prefs().island_wave_color) }

/// Returns cached `island_idle_pill` from `MediaPrefs` (default `true`).
pub(crate) fn island_idle_pill() -> bool { prefs().island_idle_pill }

/// Returns cached `island_monitors` from `MediaPrefs` (default `true`).
pub(crate) fn island_monitors() -> bool { prefs().island_monitors }

/// Returns cached `MediaPrefs`, loading from disk only when uncached or invalidated.
pub(crate) fn prefs() -> MediaPrefs {
    if let Ok(g) = prefs_cache().lock() {
        if let Some(ref p) = *g { return p.clone(); }
    }
    let loaded = media_prefs::load_media_prefs();
    if let Ok(mut g) = prefs_cache().lock() { *g = Some(loaded.clone()); }
    loaded
}

/// Returns whether anonymized track-switch tracing is currently enabled (zero file I/O while cached).
pub(crate) fn trace_enabled() -> bool { prefs().trace_enabled }

/// Persists a new pinned AUMID (or empty string for auto) and updates the in-memory cache.
pub(crate) fn set_pinned_app_id(app_id: &str) {
    let mut p = prefs();
    p.pinned_app_id = app_id.trim().to_string();
    let _ = media_prefs::save_media_prefs(&p);
    if let Ok(mut g) = prefs_cache().lock() { *g = Some(p); }
    clear_grace();
}

/// Handles `CMD_MEDIA_PIN_SOURCE`: invalidates cached `MediaPrefs` so disk changes from Settings take effect cleanly.
pub(crate) fn on_pin_ipc(_lp: isize) {
    invalidate_prefs();
}

/// Pure helper computing the next pinned AUMID when cycling among live sessions (`""` = auto after last).
pub(crate) fn next_pin(sessions: &[MediaSessionInfo], current_pin: &str) -> String {
    if sessions.is_empty() { return String::new(); }
    let pin = current_pin.trim();
    if pin.is_empty() { return sessions[0].app_id.clone(); }
    match sessions.iter().position(|s| s.app_id.trim().eq_ignore_ascii_case(pin)) {
        Some(i) if i + 1 < sessions.len() => sessions[i + 1].app_id.clone(),
        Some(_) => String::new(),
        None => sessions[0].app_id.clone(),
    }
}

/// Records a failed media command error (auto-clears after `ERROR_TTL_MS`).
pub(crate) fn record_command_error(msg: &str, now_ms: u64) {
    if let Ok(mut t) = err_tracker().lock() { t.record(msg, now_ms); }
}

/// Clears any active media command error after a successful command.
pub(crate) fn clear_error() {
    if let Ok(mut t) = err_tracker().lock() { t.clear(); }
}

/// Returns the active command error if within `ERROR_TTL_MS`, clearing stale entries.
pub(crate) fn last_error(now_ms: u64) -> String {
    err_tracker().lock().map_or_else(|_| String::new(), |mut t| t.get(now_ms))
}

/// Clamps playback rate to a sane range (`0.25..=4.0`), defaulting non-finite or non-positive values to `1.0`.
pub(crate) fn clamp_playback_rate(rate: f64) -> f32 {
    if rate.is_finite() && rate > 0.0 { (rate as f32).clamp(0.25, 4.0) } else { 1.0 }
}

/// Checks whether a transport command (`0 prev, 1 play/pause, 2 next, 3 stop, 4 play, 5 pause`) is allowed.
pub(crate) fn can_exec(cmd: u8, can_prev: bool, can_next: bool, can_play_pause: bool) -> bool {
    match cmd { 0 => can_prev, 2 => can_next, 1 | 3 | 4 | 5 => can_play_pause, _ => false }
}

fn live_status(status: Option<Status>) -> bool { !matches!(status, Some(Status::Closed) | Some(Status::Stopped)) }
fn status_of(s: &Session) -> Option<Status> { s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok()) }

/// Pure grace-window selection step (A01, A02, A03).
/// Returns `(selected_index, pinned_missing, hold_prev)`: while `hold_prev` is `true`, callers suppress
/// flipping to paused sessions (e.g. paused Chrome) until the single-shot 1500 ms grace expires or clears.
pub(crate) fn select_with_grace(
    grace: &mut media_prefs::GraceWindow,
    pinned_app_id: &str,
    prev_live_id: Option<&str>,
    sys_idx: Option<usize>,
    pairs: &[(String, bool)],
    now_ms: u64,
) -> (Option<usize>, bool, bool) {
    let pin = pinned_app_id.trim();
    let any_playing = pairs.iter().any(|(_, playing)| *playing);
    let prev_in_live = !grace.prev_app_id.is_empty()
        && pairs.iter().any(|(id, _)| id.trim().eq_ignore_ascii_case(&grace.prev_app_id));
    if pin.is_empty() && !any_playing && !grace.prev_app_id.is_empty() && !prev_in_live {
        if grace.on_lost(now_ms) {
            return (None, false, true);
        }
        grace.clear();
    }
    let effective_prev = prev_live_id.or_else(|| (!grace.prev_app_id.is_empty()).then_some(grace.prev_app_id.as_str()));
    let (sel_idx, pinned_missing) = media_prefs::select_session_index(pin, effective_prev, sys_idx, pairs);
    if let Some(i) = sel_idx {
        grace.on_present(&pairs[i].0);
    } else if !pin.is_empty() {
        grace.clear();
    }
    (sel_idx, pinned_missing, false)
}

/// Schedules a single delayed re-evaluation when the active grace window expires.
pub(crate) fn schedule_grace_expiry(notify_hwnd: isize) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if PENDING.swap(true, Relaxed) { return; }
    let wait_ms = grace_cache().lock().ok()
        .and_then(|g| g.lost_since_ms)
        .map_or(media_prefs::GRACE_MS, |start| media_prefs::GRACE_MS.saturating_sub(crate::quick::wall_ms().saturating_sub(start)))
        .max(20)
        + 20;
    let started = crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        std::thread::sleep(Duration::from_millis(wait_ms));
        PENDING.store(false, Relaxed);
        crate::quick::read_media();
        crate::island::notify_media(notify_hwnd);
    });
    if !started { PENDING.store(false, Relaxed); }
}

/// Enumerates live GSMTC sessions and selects the preferred session according to `MediaPrefs` and `GraceWindow` (C01, A01-A03).
/// Returns `(selected_session, live_sessions, pinned_app_id, pinned_missing, hold_grace)`.
pub(crate) fn select_session_with_grace(manager: &Manager, previous: Option<Session>) -> (Option<Session>, Vec<MediaSessionInfo>, String, bool, bool) {
    let p = prefs();
    let cur_id = manager.GetCurrentSession().ok().filter(|s| live_status(status_of(s))).and_then(|s| s.SourceAppUserModelId().ok().map(|a| a.to_string()));
    let prev_id = previous.filter(|s| live_status(status_of(s))).and_then(|s| s.SourceAppUserModelId().ok().map(|a| a.to_string()));
    let (mut live, mut infos, mut pairs) = (Vec::new(), Vec::new(), Vec::new());
    if let Ok(list) = manager.GetSessions() {
        for i in 0..list.Size().unwrap_or(0) {
            let Ok(s) = list.GetAt(i) else { continue };
            let st = status_of(&s);
            if !live_status(st) { continue; }
            let app_id = s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
            let playing = st == Some(Status::Playing);
            let display_name = media_prefs::friendly_source_name(&app_id);
            let title = s.TryGetMediaPropertiesAsync().ok().and_then(|a| a.join().ok()).and_then(|pr| pr.Title().ok()).map(|t| t.to_string()).unwrap_or_default();
            pairs.push((app_id.clone(), playing));
            infos.push(MediaSessionInfo { app_id, display_name, playing, title });
            live.push(s);
        }
    }
    let sys_idx = cur_id.as_deref().and_then(|cid| pairs.iter().position(|(id, _)| id.eq_ignore_ascii_case(cid)));
    let now = crate::quick::wall_ms();
    let (sel_idx, pinned_missing, hold_grace) = grace_cache().lock().map_or_else(
        |_| {
            let (i, m) = media_prefs::select_session_index(&p.pinned_app_id, prev_id.as_deref(), sys_idx, &pairs);
            (i, m, false)
        },
        |mut g| select_with_grace(&mut g, &p.pinned_app_id, prev_id.as_deref(), sys_idx, &pairs, now),
    );
    (sel_idx.and_then(|i| live.into_iter().nth(i)), infos, p.pinned_app_id, pinned_missing, hold_grace)
}

/// Enumerates live GSMTC sessions and selects the preferred session according to `MediaPrefs` (C01).
/// Returns `(selected_session, live_sessions, pinned_app_id, pinned_missing)`.
pub(crate) fn select_session(manager: &Manager, previous: Option<Session>) -> (Option<Session>, Vec<MediaSessionInfo>, String, bool) {
    let (s, infos, pin, missing, _) = select_session_with_grace(manager, previous);
    (s, infos, pin, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_tracker_expires_after_ttl_and_clears() {
        let mut t = ErrorTracker::default();
        assert_eq!(t.get(1_000), "");
        t.record("Not supported", 1_000);
        assert_eq!(t.get(1_000 + ERROR_TTL_MS), "Not supported");
        assert_eq!(t.get(1_000 + ERROR_TTL_MS + 1), "");
        t.record("Busy", 5_000);
        t.clear();
        assert_eq!(t.get(5_010), "");
    }

    #[test]
    fn capability_guard_and_rate_clamping() {
        assert!(!can_exec(0, false, true, true));
        assert!(can_exec(0, true, false, false));
        assert!(!can_exec(2, true, false, true));
        assert!(can_exec(2, false, true, false));
        assert!(!can_exec(1, true, true, false));
        assert!(can_exec(1, false, false, true));
        assert_eq!(clamp_playback_rate(1.5), 1.5);
        assert_eq!(clamp_playback_rate(0.0), 1.0);
        assert_eq!(clamp_playback_rate(f64::NAN), 1.0);
        assert_eq!(clamp_playback_rate(9.0), 4.0);
        assert_eq!(clamp_playback_rate(0.1), 0.25);
    }

    #[test]
    fn next_pin_cycles_sessions_and_returns_to_auto() {
        let s = |id: &str| MediaSessionInfo { app_id: id.into(), display_name: id.into(), playing: true, title: String::new() };
        let list = vec![s("Yandex.Music"), s("chrome.exe")];
        assert_eq!(next_pin(&list, ""), "Yandex.Music");
        assert_eq!(next_pin(&list, "Yandex.Music"), "chrome.exe");
        assert_eq!(next_pin(&list, "chrome.exe"), "");
        assert_eq!(next_pin(&list, "missing.exe"), "Yandex.Music");
        assert_eq!(next_pin(&[], "Yandex.Music"), "");
    }

    #[test]
    fn grace_window_holds_against_paused_chrome_and_clears_on_pin_or_playing() {
        let mut g = media_prefs::GraceWindow::default();
        let ym = vec![("ru.yandex.desktop.music".into(), true), ("chrome.exe".into(), false)];
        assert_eq!(select_with_grace(&mut g, "", None, Some(1), &ym, 1_000), (Some(0), false, false));
        // Yandex transiently drops while Chrome is paused -> hold (do not flip to Chrome)
        let paused_chrome = vec![("chrome.exe".into(), false)];
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &paused_chrome, 1_100), (None, false, true));
        // Duplicate drop does not extend timer past 1_100 + 1_500 = 2_600
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &paused_chrome, 2_000), (None, false, true));
        assert_eq!(g.lost_since_ms, Some(1_100));
        // Yandex returns before expiry -> clears lost timer and stays on Yandex
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &ym, 2_200), (Some(0), false, false));
        assert_eq!(g.lost_since_ms, None);
        // Drop again and expire at +1500 ms -> flips cleanly to paused Chrome once
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &paused_chrome, 3_000), (None, false, true));
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &paused_chrome, 4_500), (Some(0), false, false));
        assert_eq!(g.prev_app_id, "chrome.exe");
        // Another session actively playing overrides grace immediately (A03)
        g.on_present("ru.yandex.desktop.music");
        let playing_chrome = vec![("chrome.exe".into(), true)];
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &playing_chrome, 5_000), (Some(0), false, false));
        // Explicit pin clears grace immediately (A02)
        g.on_present("ru.yandex.desktop.music");
        assert_eq!(select_with_grace(&mut g, "", None, Some(0), &paused_chrome, 6_000), (None, false, true));
        g.clear();
        assert_eq!(select_with_grace(&mut g, "chrome.exe", None, Some(0), &paused_chrome, 6_100), (Some(0), false, false));
    }
}
