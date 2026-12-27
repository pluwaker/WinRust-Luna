//! Shared media session snapshot storage and track-key computation for Luna.
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};

use sha2::{Digest, Sha256};

use crate::style::write_atomic_bytes;
use super::{assets::is_safe_asset_id, media_prefs::MediaSessionInfo, schema_widget::{escape_val, is_safe_id, unescape_val}};

const STATE_FILE: &str = "state.txt";

#[derive(Clone, Debug, PartialEq)]
pub struct MediaSnapshot {
    pub generation: u64,
    pub track_key: String,
    pub title: String,
    pub artist: String,
    pub app_id: String,
    pub playing: bool,
    pub pos_ms: i64,
    pub len_ms: i64,
    pub at_utc_ms: u64,
    pub can_seek: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_play_pause: bool,
    pub cover_file: String,
    pub output_name: String,
    pub pinned_app_id: String,
    pub pinned_missing: bool,
    pub playback_rate: f32,
    pub last_error: String,
    pub sessions: Vec<MediaSessionInfo>,
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            generation: 0, track_key: String::new(), title: String::new(), artist: String::new(),
            app_id: String::new(), playing: false, pos_ms: 0, len_ms: 0, at_utc_ms: 0,
            can_seek: false, can_prev: false, can_next: false, can_play_pause: false,
            cover_file: String::new(), output_name: String::new(),
            pinned_app_id: String::new(), pinned_missing: false, playback_rate: 1.0,
            last_error: String::new(), sessions: Vec::new(),
        }
    }
}

impl MediaSnapshot {
    /// Interpolates playback position using clamped `playback_rate` (`0.25..=4.0`), frozen on pause.
    pub fn pos_now_ms(&self, now_utc_ms: u64) -> i64 {
        let raw = if self.playing {
            let rate = if self.playback_rate.is_finite() && self.playback_rate > 0.0 {
                self.playback_rate.clamp(0.25, 4.0) as f64
            } else { 1.0 };
            let delta = (now_utc_ms.saturating_sub(self.at_utc_ms) as f64 * rate).round() as i64;
            self.pos_ms.saturating_add(delta)
        } else {
            self.pos_ms
        };
        let clamped = raw.max(0);
        if self.len_ms > 0 { clamped.min(self.len_ms) } else { clamped }
    }
}

/// Computes a deterministic safe 32-hex-char SHA-256 prefix distinguishing app, title, artist, and duration.
pub fn compute_track_key(app_id: &str, title: &str, artist: &str, len_ms: i64) -> String {
    let mut h = Sha256::new();
    h.update(app_id.trim().to_ascii_lowercase().as_bytes());
    h.update([0]);
    h.update(title.trim().to_lowercase().as_bytes());
    h.update([0]);
    h.update(artist.trim().to_lowercase().as_bytes());
    h.update([0]);
    h.update(len_ms.to_string().as_bytes());
    let digest = h.finalize();
    let mut out = String::with_capacity(32);
    for b in &digest[..16] { out.push_str(&format!("{b:02x}")); }
    out
}

pub fn format_media(s: &MediaSnapshot) -> String {
    let rate = if s.playback_rate.is_finite() && s.playback_rate > 0.0 { s.playback_rate.clamp(0.25, 4.0) } else { 1.0 };
    let mut out = format!(
        "generation={}\ntrack_key={}\ntitle={}\nartist={}\napp_id={}\nplaying={}\npos_ms={}\nlen_ms={}\nat_utc_ms={}\ncan_seek={}\ncan_prev={}\ncan_next={}\ncan_play_pause={}\ncover_file={}\noutput_name={}\npinned_app_id={}\npinned_missing={}\nplayback_rate={}\nlast_error={}\n",
        s.generation, s.track_key.trim(), escape_val(&s.title), escape_val(&s.artist),
        escape_val(&s.app_id), u8::from(s.playing), s.pos_ms, s.len_ms, s.at_utc_ms,
        u8::from(s.can_seek), u8::from(s.can_prev), u8::from(s.can_next), u8::from(s.can_play_pause),
        s.cover_file.trim(), escape_val(&s.output_name),
        escape_val(s.pinned_app_id.trim()), u8::from(s.pinned_missing), rate, escape_val(&s.last_error),
    );
    for (i, sess) in s.sessions.iter().enumerate() {
        out.push_str(&format!(
            "s.{i}.app_id={}\ns.{i}.display_name={}\ns.{i}.playing={}\ns.{i}.title={}\n",
            escape_val(&sess.app_id), escape_val(&sess.display_name), u8::from(sess.playing), escape_val(&sess.title),
        ));
    }
    out
}

pub fn parse_media(text: &str) -> Option<MediaSnapshot> {
    let mut s = MediaSnapshot::default();
    let mut saw_any = false;
    let mut raw_sessions: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    let b = |v: &str| v == "1" || v == "true";
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let (k, v) = line.split_once('=')?;
        let (k, v) = (k.trim(), v.trim());
        saw_any = true;
        if let Some(rest) = k.strip_prefix("s.") {
            if let Some((idx_s, field)) = rest.split_once('.') {
                if let Ok(idx) = idx_s.parse::<usize>() {
                    raw_sessions.entry(idx).or_default().insert(field.to_string(), v.to_string());
                    continue;
                }
            }
        }
        match k {
            "generation" => s.generation = v.parse().ok()?,
            "track_key" => {
                if !v.is_empty() && !is_safe_id(v) { return None; }
                s.track_key = v.to_string();
            }
            "title" => s.title = unescape_val(v),
            "artist" => s.artist = unescape_val(v),
            "app_id" => s.app_id = unescape_val(v),
            "playing" => s.playing = b(v),
            "pos_ms" => s.pos_ms = v.parse().ok()?,
            "len_ms" => s.len_ms = v.parse().ok()?,
            "at_utc_ms" => s.at_utc_ms = v.parse().ok()?,
            "can_seek" => s.can_seek = b(v),
            "can_prev" => s.can_prev = b(v),
            "can_next" => s.can_next = b(v),
            "can_play_pause" => s.can_play_pause = b(v),
            "cover_file" => {
                if !v.is_empty() && !is_safe_asset_id(v) { return None; }
                s.cover_file = v.to_string();
            }
            "output_name" => s.output_name = unescape_val(v),
            "pinned_app_id" => s.pinned_app_id = unescape_val(v),
            "pinned_missing" => s.pinned_missing = b(v),
            "playback_rate" => {
                let r: f32 = v.parse().ok()?;
                s.playback_rate = if r.is_finite() && r > 0.0 { r.clamp(0.25, 4.0) } else { 1.0 };
            }
            "last_error" => s.last_error = unescape_val(v),
            _ => {}
        }
    }
    for (_, map) in raw_sessions {
        let app_id = map.get("app_id").map(|v| unescape_val(v)).unwrap_or_default();
        if app_id.is_empty() { continue; }
        s.sessions.push(MediaSessionInfo {
            app_id,
            display_name: map.get("display_name").map(|v| unescape_val(v)).unwrap_or_default(),
            playing: map.get("playing").is_some_and(|v| b(v)),
            title: map.get("title").map(|v| unescape_val(v)).unwrap_or_default(),
        });
    }
    saw_any.then_some(s)
}

pub fn media_dir() -> Option<PathBuf> { super::dir().map(|d| d.join("media")) }

pub fn media_cover_path(cover_file: &str) -> Option<PathBuf> {
    if !is_safe_asset_id(cover_file) { return None; }
    media_dir().map(|d| d.join(cover_file))
}

pub fn load_media_snapshot_in(d: &Path) -> Option<MediaSnapshot> {
    std::fs::read_to_string(d.join("media").join(STATE_FILE)).ok().and_then(|t| parse_media(&t))
}

pub fn save_media_snapshot_in(d: &Path, snap: &MediaSnapshot) -> io::Result<()> {
    if !snap.track_key.is_empty() && !is_safe_id(&snap.track_key) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe track_key"));
    }
    if !snap.cover_file.is_empty() && !is_safe_asset_id(&snap.cover_file) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe cover_file"));
    }
    write_atomic_bytes(&d.join("media").join(STATE_FILE), format_media(snap).as_bytes())
}

pub fn load_media_snapshot() -> Option<MediaSnapshot> { super::dir().and_then(|d| load_media_snapshot_in(&d)) }

pub fn save_media_snapshot(snap: &MediaSnapshot) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_media_snapshot_in(&d, snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_key_rate_interpolation_and_pause_freeze() {
        let k1 = compute_track_key("YandexMusic", "Midnight", "Artist A", 180_000);
        let k2 = compute_track_key("YandexMusic", "Midnight", "Artist B", 180_000);
        assert_eq!(k1.len(), 32);
        assert_ne!(k1, k2);

        let mut s = MediaSnapshot { playing: true, pos_ms: 10_000, len_ms: 20_000, at_utc_ms: 1_000, playback_rate: 1.5, ..MediaSnapshot::default() };
        assert_eq!(s.pos_now_ms(3_000), 13_000);
        assert_eq!(s.pos_now_ms(20_000), 20_000);
        s.playback_rate = f32::NAN;
        assert_eq!(s.pos_now_ms(3_000), 12_000);
        s.playing = false;
        assert_eq!(s.pos_now_ms(9_000), 10_000);
    }

    #[test]
    fn media_m4_round_trip_m3_compat_and_traversal_rejection() {
        let m3_text = "generation=2\ntrack_key=abcd\ntitle=Old\nartist=A\nplaying=1\npos_ms=500\nlen_ms=1000\n";
        let legacy = parse_media(m3_text).unwrap();
        assert_eq!((legacy.playback_rate, legacy.pinned_missing, legacy.sessions.len()), (1.0, false, 0));

        let d = std::env::temp_dir().join(format!("winrust-luna-media-m4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let snap = MediaSnapshot {
            generation: 5, track_key: compute_track_key("app", "A=B\nC", "X\\Y", 60_000),
            title: "A=B\nC".into(), artist: "X\\Y".into(), app_id: "Yandex.Music".into(),
            playing: true, pos_ms: 1500, len_ms: 60_000, at_utc_ms: 99_000,
            can_seek: true, can_prev: true, can_next: false, can_play_pause: true,
            cover_file: "cover1.jpg".into(), output_name: "Headphones".into(),
            pinned_app_id: "Yandex.Music".into(), pinned_missing: false, playback_rate: 1.25,
            last_error: "ok=1".into(),
            sessions: vec![MediaSessionInfo { app_id: "Yandex.Music".into(), display_name: "Яндекс Музыка".into(), playing: true, title: "T=1".into() }],
        };
        save_media_snapshot_in(&d, &snap).unwrap();
        assert_eq!(load_media_snapshot_in(&d), Some(snap.clone()));
        assert!(parse_media("cover_file=../secret.png\n").is_none());
        assert!(media_cover_path("../x.jpg").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
