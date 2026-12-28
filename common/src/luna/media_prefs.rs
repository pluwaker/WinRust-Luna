//! Media source preferences, friendly AUMID names, GSMTC priority selection (C01), and grace window.
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::schema_widget::{escape_val, unescape_val};

const PREFS_FILE: &str = "prefs.txt";
pub const GRACE_MS: u64 = 1500;
pub const DEFAULT_WAVE_COLOR: u32 = 0xFF3B47;

/// Source of the Dynamic Island music wave color (`accent`, `cover`, or `custom`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WaveColorMode {
    #[default]
    Accent,
    Cover,
    Custom,
}

impl WaveColorMode {
    pub const ALL: [WaveColorMode; 3] = [Self::Accent, Self::Cover, Self::Custom];

    pub fn as_str(self) -> &'static str {
        match self { Self::Accent => "accent", Self::Cover => "cover", Self::Custom => "custom" }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "cover" => Self::Cover,
            "custom" => Self::Custom,
            _ => Self::Accent,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaPrefs {
    pub pinned_app_id: String,
    pub trace_enabled: bool,
    pub top_gap_dip: u8,
    pub dock_magnify: bool,
    pub dock_magnify_pct: u8,
    pub dock_gap_dip: u8,
    pub smart_guides: bool,
    pub widget_animations: bool,
    pub island_dashboard: bool,
    pub island_wave: bool,
    pub island_wave_mode: WaveColorMode,
    pub island_wave_color: u32,
    pub island_idle_pill: bool,
    pub island_monitors: bool,
}

impl Default for MediaPrefs {
    fn default() -> Self {
        Self {
            pinned_app_id: String::new(),
            trace_enabled: false,
            top_gap_dip: 0,
            dock_magnify: true,
            dock_magnify_pct: 125,
            dock_gap_dip: 14,
            smart_guides: true,
            widget_animations: true,
            island_dashboard: true,
            island_wave: true,
            island_wave_mode: WaveColorMode::Accent,
            island_wave_color: DEFAULT_WAVE_COLOR,
            island_idle_pill: true,
            island_monitors: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSessionInfo {
    pub app_id: String,
    pub display_name: String,
    pub playing: bool,
    pub title: String,
}

/// Single-shot 1500 ms loss grace window so transient WinRT session drops never flicker or re-extend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraceWindow {
    pub prev_app_id: String,
    pub lost_since_ms: Option<u64>,
}

impl GraceWindow {
    pub fn on_present(&mut self, app_id: &str) {
        self.prev_app_id = app_id.trim().to_string();
        self.lost_since_ms = None;
    }

    /// Returns `true` while still inside the single-shot 1500 ms grace period; `false` once expired (clears timer).
    /// Duplicate loss events do NOT reset `lost_since_ms`.
    pub fn on_lost(&mut self, now_ms: u64) -> bool {
        let start = *self.lost_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(start) < GRACE_MS {
            true
        } else {
            self.lost_since_ms = None;
            false
        }
    }

    pub fn clear(&mut self) {
        self.prev_app_id.clear();
        self.lost_since_ms = None;
    }
}

/// Maps known AUMIDs/executable stems to user-friendly labels without touching browser internals.
pub fn friendly_source_name(app_id: &str) -> String {
    let raw = app_id.trim();
    if raw.is_empty() { return String::new(); }
    let low = raw.to_ascii_lowercase();
    if low.contains("yandex") && low.contains("music") {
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
            "top_gap_dip" => p.top_gap_dip = v.trim().parse::<u8>().unwrap_or(0).min(64),
            "dock_magnify" => p.dock_magnify = v.trim() == "1" || v.trim() == "true",
            "dock_magnify_pct" => p.dock_magnify_pct = v.trim().parse::<u8>().unwrap_or(125).clamp(100, 150),
            "dock_gap_dip" => p.dock_gap_dip = v.trim().parse::<u8>().unwrap_or(14).min(24),
            "smart_guides" => p.smart_guides = v.trim() == "1" || v.trim() == "true",
            "widget_animations" => p.widget_animations = v.trim() == "1" || v.trim() == "true",
            "island_dashboard" => p.island_dashboard = v.trim() == "1" || v.trim() == "true",
            "island_wave" => p.island_wave = v.trim() == "1" || v.trim() == "true",
            "island_wave_mode" => p.island_wave_mode = WaveColorMode::parse(v),
            "island_wave_color" => p.island_wave_color = u32::from_str_radix(v.trim().trim_start_matches('#'), 16).map(|c| c & 0x00FF_FFFF).unwrap_or(DEFAULT_WAVE_COLOR),
            "island_idle_pill" => p.island_idle_pill = v.trim() == "1" || v.trim() == "true",
            "island_monitors" => p.island_monitors = v.trim() == "1" || v.trim() == "true",
            _ => {}
        }
    }
    p
}

pub fn save_media_prefs_in(d: &Path, prefs: &MediaPrefs) -> io::Result<()> {
    let text = format!(
        "pinned_app_id={}\ntrace_enabled={}\ntop_gap_dip={}\ndock_magnify={}\ndock_magnify_pct={}\ndock_gap_dip={}\nsmart_guides={}\nwidget_animations={}\nisland_dashboard={}\nisland_wave={}\nisland_wave_mode={}\nisland_wave_color={:06X}\nisland_idle_pill={}\nisland_monitors={}\n",
        escape_val(prefs.pinned_app_id.trim()),
        u8::from(prefs.trace_enabled),
        prefs.top_gap_dip.min(64),
        u8::from(prefs.dock_magnify),
        prefs.dock_magnify_pct.clamp(100, 150),
        prefs.dock_gap_dip.min(24),
        u8::from(prefs.smart_guides),
        u8::from(prefs.widget_animations),
        u8::from(prefs.island_dashboard),
        u8::from(prefs.island_wave),
        prefs.island_wave_mode.as_str(),
        prefs.island_wave_color & 0x00FF_FFFF,
        u8::from(prefs.island_idle_pill),
        u8::from(prefs.island_monitors),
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
    fn friendly_names_map_known_players_including_ru_yandex_desktop() {
        assert_eq!(friendly_source_name("Yandex.Music"), "Яндекс Музыка");
        assert_eq!(friendly_source_name("ru.yandex.desktop.music"), "Яндекс Музыка");
        assert_eq!(friendly_source_name("yandexmusic.exe"), "Яндекс Музыка");
        assert_eq!(friendly_source_name("SpotifyAB.SpotifyMusic!Spotify"), "Spotify");
        assert_eq!(friendly_source_name("chrome.exe"), "Chrome");
        assert_eq!(friendly_source_name("msedge.exe"), "Edge");
        assert_eq!(friendly_source_name(r"C:\Apps\MyPlayer.exe"), "MyPlayer");
    }

    #[test]
    fn c01_session_priority_handles_single_dual_pinned_pause_and_missing() {
        let s = |id: &str, pl: bool| (id.to_string(), pl);
        assert_eq!(select_session_index("", None, Some(0), &[s("Yandex.Music", true)]), (Some(0), false));
        assert_eq!(select_session_index("", None, Some(0), &[s("chrome.exe", false)]), (Some(0), false));
        let both = [s("chrome.exe", false), s("Yandex.Music", true)];
        assert_eq!(select_session_index("", Some("chrome.exe"), Some(0), &both), (Some(1), false));
        let both_play = [s("chrome.exe", true), s("Yandex.Music", true)];
        assert_eq!(select_session_index("", None, Some(1), &both_play), (Some(1), false));
        assert_eq!(select_session_index("Yandex.Music", None, Some(0), &[s("chrome.exe", true), s("yandex.music", false)]), (Some(1), false));
        assert_eq!(select_session_index("", Some("Yandex.Music"), Some(0), &[s("chrome.exe", false), s("Yandex.Music", false)]), (Some(1), false));
        assert_eq!(select_session_index("Yandex.Music", None, Some(0), &[s("chrome.exe", true)]), (Some(0), true));
        assert_eq!(select_session_index("Yandex.Music", None, None, &[]), (None, true));
    }

    #[test]
    fn grace_window_does_not_extend_on_duplicates_and_clears_on_return_or_pin() {
        let mut g = GraceWindow::default();
        g.on_present("ru.yandex.desktop.music");
        assert_eq!(g.prev_app_id, "ru.yandex.desktop.music");
        assert!(g.on_lost(1000));
        assert!(g.on_lost(1500)); // duplicate loss does NOT reset start
        assert!(g.on_lost(2000));
        assert_eq!(g.lost_since_ms, Some(1000));
        assert!(!g.on_lost(2500)); // expires at 1000 + 1500
        assert_eq!(g.lost_since_ms, None);
        // Return before expiry clears timer
        assert!(g.on_lost(5000));
        g.on_present("ru.yandex.desktop.music");
        assert_eq!(g.lost_since_ms, None);
        // Clear on explicit pin
        assert!(g.on_lost(6000));
        g.clear();
        assert!(g.prev_app_id.is_empty() && g.lost_since_ms.is_none());
    }

    #[test]
    fn media_prefs_round_trip_with_top_gap_dip() {
        let d = std::env::temp_dir().join(format!("winrust-luna-mprefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = MediaPrefs {
            pinned_app_id: "ru.yandex.desktop.music".into(), trace_enabled: true, top_gap_dip: 12,
            dock_magnify: false, dock_magnify_pct: 140, dock_gap_dip: 18,
            smart_guides: false, widget_animations: false, island_dashboard: false,
            island_wave: true, island_wave_mode: WaveColorMode::Cover, island_wave_color: 0x44CCFF,
            island_idle_pill: false, island_monitors: true,
        };
        save_media_prefs_in(&d, &p).unwrap();
        assert_eq!(load_media_prefs_in(&d), p);
        let p_custom = MediaPrefs { island_wave_mode: WaveColorMode::Custom, ..p };
        save_media_prefs_in(&d, &p_custom).unwrap();
        assert_eq!(load_media_prefs_in(&d), p_custom);
        // Legacy prefs without dock_*/island_*/smart_guides keys get defaults.
        std::fs::write(d.join("media").join(PREFS_FILE), "top_gap_dip=6\n").unwrap();
        let legacy = load_media_prefs_in(&d);
        assert_eq!((legacy.top_gap_dip, legacy.dock_magnify, legacy.dock_magnify_pct, legacy.dock_gap_dip), (6, true, 125, 14));
        assert!(legacy.smart_guides && legacy.widget_animations && legacy.island_dashboard);
        assert!(legacy.island_wave && legacy.island_idle_pill && legacy.island_monitors);
        assert_eq!(legacy.island_wave_mode, WaveColorMode::Accent);
        assert_eq!(legacy.island_wave_color, DEFAULT_WAVE_COLOR);
        let _ = std::fs::remove_dir_all(&d);
    }
}
