//! Media source preferences, friendly AUMID names, and GSMTC session priority selection (C01).
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::schema_widget::{escape_val, unescape_val};

const PREFS_FILE: &str = "prefs.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaPrefs {
    pub pinned_app_id: String,
    pub trace_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSessionInfo {
    pub app_id: String,
    pub display_name: String,
    pub playing: bool,
    pub title: String,
}

/// Maps known AUMIDs/executable stems to user-friendly labels without touching browser internals.
pub fn friendly_source_name(app_id: &str) -> String {
    let raw = app_id.trim();
    if raw.is_empty() { return String::new(); }
    let low = raw.to_ascii_lowercase();
    if low.contains("yandex.music") || low.contains("yandexmusic") || low.contains("yandex music") {
        return "Яндекс Музыка".into();
    }
    for (needle, label) in [
        ("spotify", "Spotify"), ("chrome", "Chrome"), ("msedge", "Edge"),
        ("firefox", "Firefox"), ("opera", "Opera"), ("brave", "Brave"),
        ("vlc", "VLC"), ("foobar2000", "foobar2000"),
    ] {
        if low.contains(needle) { return label.into(); }
    }
    let tail = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    let stem = tail.rsplit_once('!').map(|(_, s)| s).unwrap_or(tail);
    let cleaned = stem.strip_suffix(".exe").or_else(|| stem.strip_suffix(".EXE")).unwrap_or(stem);
    cleaned.trim().to_string()
}

/// Selects the active GSMTC session index using TZ §06 priority:
/// 1) pinned live session, 2) playing session (preferring `system_current`),
/// 3) previously displayed live session (survives brief pause), 4) `system_current` or first session.
/// Returns `(selected_index, pinned_missing)`.
pub fn select_session_index(
    pinned_app_id: &str,
    previous_app_id: Option<&str>,
    system_current: Option<usize>,
    sessions: &[(String, bool)],
) -> (Option<usize>, bool) {
    if sessions.is_empty() {
        return (None, !pinned_app_id.trim().is_empty());
    }
    let pin = pinned_app_id.trim();
    let pinned_missing = if !pin.is_empty() {
        if let Some(i) = sessions.iter().position(|(id, _)| id.trim().eq_ignore_ascii_case(pin)) {
            return (Some(i), false);
        }
        true
    } else {
        false
    };
    let sys_ok = system_current.filter(|&i| i < sessions.len());
    if let Some(i) = sys_ok.filter(|&i| sessions[i].1) {
        return (Some(i), pinned_missing);
    }
    if let Some(i) = sessions.iter().position(|(_, playing)| *playing) {
        return (Some(i), pinned_missing);
    }
    if let Some(prev) = previous_app_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(i) = sessions.iter().position(|(id, _)| id.trim().eq_ignore_ascii_case(prev)) {
            return (Some(i), pinned_missing);
        }
    }
    (sys_ok.or(Some(0)), pinned_missing)
}

pub fn load_media_prefs_in(d: &Path) -> MediaPrefs {
    let Ok(text) = std::fs::read_to_string(d.join("media").join(PREFS_FILE)) else {
        return MediaPrefs::default();
    };
    let mut p = MediaPrefs::default();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        match k.trim() {
            "pinned_app_id" => p.pinned_app_id = unescape_val(v.trim()),
            "trace_enabled" => p.trace_enabled = v.trim() == "1" || v.trim() == "true",
            _ => {}
        }
    }
    p
}

pub fn save_media_prefs_in(d: &Path, prefs: &MediaPrefs) -> io::Result<()> {
    let text = format!(
        "pinned_app_id={}\ntrace_enabled={}\n",
        escape_val(prefs.pinned_app_id.trim()),
        u8::from(prefs.trace_enabled),
    );
    write_atomic_bytes(&d.join("media").join(PREFS_FILE), text.as_bytes())
}

pub fn load_media_prefs() -> MediaPrefs {
    super::dir().map(|d| load_media_prefs_in(&d)).unwrap_or_default()
}

pub fn save_media_prefs(prefs: &MediaPrefs) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_media_prefs_in(&d, prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_names_map_known_players_and_clean_stems() {
        assert_eq!(friendly_source_name("Yandex.Music"), "Яндекс Музыка");
        assert_eq!(friendly_source_name("yandexmusic.exe"), "Яндекс Музыка");
        assert_eq!(friendly_source_name("SpotifyAB.SpotifyMusic!Spotify"), "Spotify");
        assert_eq!(friendly_source_name("chrome.exe"), "Chrome");
        assert_eq!(friendly_source_name("msedge.exe"), "Edge");
        assert_eq!(friendly_source_name(r"C:\Apps\MyPlayer.exe"), "MyPlayer");
    }

    #[test]
    fn c01_session_priority_handles_single_dual_pinned_pause_and_missing() {
        let s = |id: &str, pl: bool| (id.to_string(), pl);
        // Yandex alone & browser alone
        assert_eq!(select_session_index("", None, Some(0), &[s("Yandex.Music", true)]), (Some(0), false));
        assert_eq!(select_session_index("", None, Some(0), &[s("chrome.exe", false)]), (Some(0), false));
        // Both together: playing beats paused; system_current wins when both play
        let both = [s("chrome.exe", false), s("Yandex.Music", true)];
        assert_eq!(select_session_index("", Some("chrome.exe"), Some(0), &both), (Some(1), false));
        let both_play = [s("chrome.exe", true), s("Yandex.Music", true)];
        assert_eq!(select_session_index("", None, Some(1), &both_play), (Some(1), false));
        // Pinned stays bound even when paused while another plays
        assert_eq!(select_session_index("Yandex.Music", None, Some(0), &[s("chrome.exe", true), s("yandex.music", false)]), (Some(1), false));
        // Previous survives brief pause when nothing plays
        assert_eq!(select_session_index("", Some("Yandex.Music"), Some(0), &[s("chrome.exe", false), s("Yandex.Music", false)]), (Some(1), false));
        // Pinned disappearing sets pinned_missing = true and falls back gracefully
        assert_eq!(select_session_index("Yandex.Music", None, Some(0), &[s("chrome.exe", true)]), (Some(0), true));
        assert_eq!(select_session_index("Yandex.Music", None, None, &[]), (None, true));
    }

    #[test]
    fn media_prefs_round_trip() {
        let d = std::env::temp_dir().join(format!("winrust-luna-mprefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = MediaPrefs { pinned_app_id: "Yandex.Music".into(), trace_enabled: true };
        save_media_prefs_in(&d, &p).unwrap();
        assert_eq!(load_media_prefs_in(&d), p);
        let _ = std::fs::remove_dir_all(&d);
    }
}
