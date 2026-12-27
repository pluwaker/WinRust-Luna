//! Cached media source preferences, live GSMTC enumeration, capability guards, and command error tracking (C01, C06).

use std::sync::{Mutex, OnceLock};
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

/// Invalidates cached `MediaPrefs` (called on `CMD_MEDIA_PIN_SOURCE` and `CMD_RELOAD`).
pub(crate) fn invalidate_prefs() {
    if let Ok(mut g) = prefs_cache().lock() { *g = None; }
}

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

/// Enumerates live GSMTC sessions and selects the preferred session according to `MediaPrefs` (C01).
/// Returns `(selected_session, live_sessions, pinned_app_id, pinned_missing)`.
pub(crate) fn select_session(manager: &Manager, previous: Option<Session>) -> (Option<Session>, Vec<MediaSessionInfo>, String, bool) {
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
    let (sel_idx, pinned_missing) = media_prefs::select_session_index(&p.pinned_app_id, prev_id.as_deref(), sys_idx, &pairs);
    (sel_idx.and_then(|i| live.into_iter().nth(i)), infos, p.pinned_app_id, pinned_missing)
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
}
