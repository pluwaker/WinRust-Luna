

#[derive(Clone)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub app_id: String,
    /// Where the track is and how long it is, in ms (0 and 0: the player does not say). `pos` was true at `at`
    /// (ms of wall clock, see wall_ms): a playing track has moved on since.
    pub pos: i64,
    pub len: i64,
    pub at: u64,
    pub can_seek: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_play_pause: bool,
    pub cover_file: String,
    pub track_key: String,
    pub pinned_app_id: String,
    pub pinned_missing: bool,
    pub playback_rate: f32,
    pub last_error: String,
    pub sessions: Vec<winrust_common::luna::media_prefs::MediaSessionInfo>,
}

impl Default for Media {
    fn default() -> Self {
        Self {
            title: String::new(), artist: String::new(), playing: false, app_id: String::new(),
            pos: 0, len: 0, at: 0, can_seek: false, can_prev: false, can_next: false, can_play_pause: false,
            cover_file: String::new(), track_key: String::new(),
            pinned_app_id: String::new(), pinned_missing: false, playback_rate: 1.0,
            last_error: String::new(), sessions: Vec::new(),
        }
    }
}

/// Milliseconds since 1970: the clock the track's position is kept against.
pub fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub static MEDIA: std::sync::Mutex<Option<Media>> = std::sync::Mutex::new(None);
/// The session `MEDIA` was read from. Kept apart from `Media` so cloning the displayed track (on every island tick and
/// preview paint) does not add and release a COM reference each time.
static SESSION: std::sync::Mutex<Option<Session>> = std::sync::Mutex::new(None);

use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

/// A session that still owns a playable track. Closed and Stopped are left by players when playback ends (Telegram
/// videos, browser players): keeping them showed the last track forever and sent the play button to a dead session.
pub(super) fn live_status(status: Option<Status>) -> bool {
    !matches!(status, Some(Status::Closed) | Some(Status::Stopped))
}

/// A paused track sitting at the end of its timeline has finished too; some players (notably video players in chats)
/// leave it Paused instead of reporting Stopped. Allow half a second of player rounding at the tail.
pub(super) fn ended(playing: bool, pos: i64, len: i64) -> bool {
    !playing && len > 0 && pos >= len.saturating_sub(500)
}

fn status_of(s: &Session) -> Option<Status> {
    s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok())
}

#[cfg(test)]
pub(super) fn choose<T: PartialEq>(current: Option<T>, previous: Option<T>, sessions: impl IntoIterator<Item = T>, playing: impl Fn(&T) -> bool) -> Option<T> {
    if current.as_ref().is_some_and(&playing) {
        return current;
    }
    let mut paused = None;
    for s in sessions {
        if playing(&s) {
            return Some(s);
        }
        if previous.as_ref() == Some(&s) {
            paused = Some(s);
        }
    }
    // Keep the pause button bound to the same player while its session exists.
    paused.or(current)
}

fn displayed_session() -> Option<Session> {
    SESSION.lock().ok()?.clone()
}

pub(crate) fn preferred_session(manager: &Manager) -> Option<Session> {
    crate::luna::media_source::select_session(manager, displayed_session()).0
}

/// Windows' media session manager, asked for once and kept: every new one leaves about 5 KB behind, and the Dynamic Island
/// reads the media every 1.5 s. A dead one (the service behind it restarted) is replaced.
pub(super) fn manager() -> Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as M;
    static KEPT: std::sync::Mutex<Option<M>> = std::sync::Mutex::new(None);
    static MTA: std::sync::Once = std::sync::Once::new();
    // the threads that use it come and go: COM stays up without them
    MTA.call_once(|| unsafe { let _ = windows::Win32::System::Com::CoIncrementMTAUsage(); });
    let mut kept = KEPT.lock().unwrap();
    if kept.as_ref().is_none_or(|m| m.GetSessions().is_err()) {
        *kept = M::RequestAsync().and_then(|a| a.join()).ok();
    }
    kept.clone()
}

fn session() -> Option<Session> {
    preferred_session(&manager()?)
}

pub(crate) fn read_media() {
    let Some(mgr) = manager() else {
        let at = wall_ms();
        let last_error = crate::luna::media_source::last_error(at);
        crate::luna::media_pub::publish_stopped(winrust_common::luna::media::MediaSnapshot {
            at_utc_ms: at, last_error, ..Default::default()
        });
        *MEDIA.lock().unwrap() = None;
        *SESSION.lock().unwrap() = None;
        return;
    };
    let (sel, sessions, pinned_app_id, pinned_missing, hold_grace) = crate::luna::media_source::select_session_with_grace(&mgr, displayed_session());
    if hold_grace {
        let has_track = MEDIA.lock().ok().is_some_and(|g| g.as_ref().is_some_and(|m| !m.track_key.is_empty()));
        if has_track {
            crate::luna::media_source::schedule_grace_expiry(crate::island::window_hwnd());
            return;
        }
    }
    let trace_on = crate::luna::media_source::trace_enabled();
    let mut trace_in = crate::luna::media_pub::TraceInput::default();
    let m = sel.and_then(|s| {
        let t_props = trace_on.then(std::time::Instant::now);
        let info = s.GetPlaybackInfo().ok();
        let status = info.as_ref().and_then(|i| i.PlaybackStatus().ok());
        if !live_status(status) { return None; }
        let playing = status == Some(Status::Playing);
        let playback_rate = info.as_ref().and_then(|i| i.PlaybackRate().ok()).and_then(|r| r.Value().ok()).map_or(1.0, crate::luna::media_source::clamp_playback_rate);
        let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let at = wall_ms();
        let (pos, len) = s.GetTimelineProperties().ok().and_then(|t| {
            let (start, end) = (t.StartTime().ok()?.Duration, t.EndTime().ok()?.Duration);
            let mut pos = t.Position().ok()?.Duration - start;
            if playing {
                let age = (at as i64 + 11_644_473_600_000) * 10_000 - t.LastUpdatedTime().ok()?.UniversalTime;
                if (0..36_000_000_000).contains(&age) { pos += (age as f64 * playback_rate as f64).round() as i64; }
            }
            Some((pos.clamp(0, (end - start).max(0)) / 10_000, (end - start).max(0) / 10_000))
        }).unwrap_or((0, 0));
        if ended(playing, pos, len) { return None; }
        let app_id = s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
        let ctrl = info.as_ref().and_then(|i| i.Controls().ok());
        let can_seek = ctrl.as_ref().and_then(|c| c.IsPlaybackPositionEnabled().ok()).unwrap_or(len > 0);
        let can_prev = ctrl.as_ref().and_then(|c| c.IsPreviousEnabled().ok()).unwrap_or(true);
        let can_next = ctrl.as_ref().and_then(|c| c.IsNextEnabled().ok()).unwrap_or(true);
        let can_play_pause = ctrl.as_ref().and_then(|c| c.IsPlayPauseToggleEnabled().ok()).unwrap_or(true);
        if let Some(tp) = t_props { trace_in.props_us = tp.elapsed().as_micros() as u64; }
        let track_key = if app_id.is_empty() && title.is_empty() && artist.is_empty() { String::new() } else { winrust_common::luna::media::compute_track_key(&app_id, &title, &artist, len) };
        let (cover_file, cover_us, hit) = crate::luna::media_pub::ensure_cover_traced(&track_key, &p, trace_on);
        (trace_in.cover_us, trace_in.cover_cache_hit) = (cover_us, hit);
        let last_error = crate::luna::media_source::last_error(at);
        Some((Media { title, artist, playing, app_id, pos, len, at, can_seek, can_prev, can_next, can_play_pause, cover_file, track_key, pinned_app_id: pinned_app_id.clone(), pinned_missing, playback_rate, last_error, sessions: sessions.clone() }, s))
    });
    let (media, session) = match m { Some((media, s)) => (Some(media), Some(s)), None => (None, None) };
    match &media {
        Some(m) => crate::luna::media_pub::publish_traced(winrust_common::luna::media::MediaSnapshot {
            track_key: m.track_key.clone(), title: m.title.clone(), artist: m.artist.clone(), app_id: m.app_id.clone(),
            playing: m.playing, pos_ms: m.pos, len_ms: m.len, at_utc_ms: m.at,
            can_seek: m.can_seek, can_prev: m.can_prev, can_next: m.can_next, can_play_pause: m.can_play_pause,
            cover_file: m.cover_file.clone(), pinned_app_id: m.pinned_app_id.clone(),
            pinned_missing: m.pinned_missing, playback_rate: m.playback_rate,
            last_error: m.last_error.clone(), sessions: m.sessions.clone(), ..Default::default()
        }, trace_in),
        None => {
            let at = wall_ms();
            crate::luna::media_pub::publish_stopped(winrust_common::luna::media::MediaSnapshot {
                at_utc_ms: at, pinned_app_id, pinned_missing, last_error: crate::luna::media_source::last_error(at), sessions, ..Default::default()
            });
        }
    }
    *MEDIA.lock().unwrap() = media;
    *SESSION.lock().unwrap() = session;
}

/// True when an SMTC `SourceAppUserModelId` belongs to the window's executable or AppUserModelID.
pub(crate) fn media_matches_app(app_id: &str, exe_path: &str, win_aumid: &str) -> bool {
    let id = app_id.trim().to_ascii_lowercase();
    if id.is_empty() { return false; }
    if !win_aumid.is_empty() && win_aumid.eq_ignore_ascii_case(&id) { return true; }
    let file = exe_path.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    if file.is_empty() || stem.is_empty() { return false; }
    id == file || id == stem || id.strip_suffix(".exe") == Some(stem) || (stem.len() >= 3 && id.rsplit_once('!').is_some_and(|(_, app)| app == stem))
}

/// 0 previous, 1 play / pause, 2 next, 3 stop, 4 play, 5 pause.
pub fn media(cmd: u8) {
    let allowed = {
        let mut g = MEDIA.lock().unwrap();
        match g.as_mut() {
            Some(m) if !crate::luna::media_source::can_exec(cmd, m.can_prev, m.can_next, m.can_play_pause) => false,
            Some(m) => {
                match cmd {
                    1 => m.playing = !m.playing,
                    3 | 5 => m.playing = false,
                    4 => m.playing = true,
                    _ => {}
                }
                true
            }
            None => true,
        }
    };
    if !allowed {
        crate::luna::media_source::record_command_error("Control unavailable", wall_ms());
        return;
    }
    let selected = displayed_session().filter(|s| live_status(status_of(s)));
    crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        if let Some(s) = selected.or_else(session) {
            let res = match cmd {
                0 => s.TrySkipPreviousAsync().and_then(|a| a.join()),
                2 => s.TrySkipNextAsync().and_then(|a| a.join()),
                3 => s.TryStopAsync().and_then(|a| a.join()),
                4 => s.TryPlayAsync().and_then(|a| a.join()),
                5 => s.TryPauseAsync().and_then(|a| a.join()),
                _ => s.TryTogglePlayPauseAsync().and_then(|a| a.join()),
            };
            match res {
                Ok(true) => crate::luna::media_source::clear_error(),
                _ => crate::luna::media_source::record_command_error("Command failed", wall_ms()),
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        read_media();
    });
}

/// Jumps to this part of the track (0 = its start, 1 = its end), if the player lets us.
pub fn seek(part: f32) {
    let len = {
        let mut m = MEDIA.lock().unwrap();
        let Some(m) = m.as_mut().filter(|m| m.len > 0) else { return };
        if !m.can_seek {
            crate::luna::media_source::record_command_error("Seek unavailable", wall_ms());
            return;
        }
        (m.pos, m.at) = ((m.len as f32 * part) as i64, wall_ms());
        m.len
    };
    crate::shared::spawn(move || {
        if let Some(s) = session() {
            let start = s.GetTimelineProperties().and_then(|t| t.StartTime()).map_or(0, |t| t.Duration);
            let res = s.TryChangePlaybackPositionAsync(start + (len as f64 * part as f64) as i64 * 10_000).and_then(|a| a.join());
            match res {
                Ok(true) => crate::luna::media_source::clear_error(),
                _ => crate::luna::media_source::record_command_error("Seek failed", wall_ms()),
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        read_media();
    });
}

// ---- VPN (#340) ----
// The tile is shown only where there is a VPN to switch: Mullvad installed, or a VPN connection set up in Windows.
// Mullvad when it is installed (its own command line client), else the VPN connections set up in Windows (rasdial).
// -1: no VPN to switch, 0 off, 1 on, 2 connecting, -2 not read yet
