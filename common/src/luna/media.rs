//! Shared media session snapshot storage and track-key computation for Luna.
use std::{io, path::{Path, PathBuf}};

use sha2::{Digest, Sha256};

use crate::style::write_atomic_bytes;
use super::{assets::is_safe_asset_id, schema_widget::{escape_val, is_safe_id, unescape_val}};

const STATE_FILE: &str = "state.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

impl MediaSnapshot {
    /// Returns interpolated playback position in ms, frozen when paused and clamped to `[0, len_ms]` when known.
    pub fn pos_now_ms(&self, now_utc_ms: u64) -> i64 {
        let raw = if self.playing {
            self.pos_ms.saturating_add(now_utc_ms.saturating_sub(self.at_utc_ms) as i64)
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
    format!(
        "generation={}\ntrack_key={}\ntitle={}\nartist={}\napp_id={}\nplaying={}\npos_ms={}\nlen_ms={}\nat_utc_ms={}\ncan_seek={}\ncan_prev={}\ncan_next={}\ncan_play_pause={}\ncover_file={}\noutput_name={}\n",
        s.generation, s.track_key.trim(), escape_val(&s.title), escape_val(&s.artist),
        escape_val(&s.app_id), u8::from(s.playing), s.pos_ms, s.len_ms, s.at_utc_ms,
        u8::from(s.can_seek), u8::from(s.can_prev), u8::from(s.can_next), u8::from(s.can_play_pause),
        s.cover_file.trim(), escape_val(&s.output_name),
    )
}

pub fn parse_media(text: &str) -> Option<MediaSnapshot> {
    let mut s = MediaSnapshot::default();
    let mut saw_any = false;
    let b = |v: &str| v == "1" || v == "true";
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let (k, v) = line.split_once('=')?;
        let (k, v) = (k.trim(), v.trim());
        saw_any = true;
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
            _ => {}
        }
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

pub fn load_media_snapshot() -> Option<MediaSnapshot> {
    super::dir().and_then(|d| load_media_snapshot_in(&d))
}

pub fn save_media_snapshot(snap: &MediaSnapshot) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_media_snapshot_in(&d, snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_key_separates_artists_and_pos_interpolates_or_freezes() {
        let k1 = compute_track_key("YandexMusic", "Midnight", "Artist A", 180_000);
        let k2 = compute_track_key("YandexMusic", "Midnight", "Artist B", 180_000);
        assert_eq!(k1.len(), 32);
        assert_ne!(k1, k2);
        assert_eq!(k1, compute_track_key("yandexmusic", "  midnight ", "artist a", 180_000));

        let mut s = MediaSnapshot { playing: true, pos_ms: 10_000, len_ms: 12_000, at_utc_ms: 1_000, ..MediaSnapshot::default() };
        assert_eq!(s.pos_now_ms(2_500), 11_500);
        assert_eq!(s.pos_now_ms(9_000), 12_000); // clamped to len_ms
        s.playing = false;
        assert_eq!(s.pos_now_ms(9_000), 10_000); // frozen on pause
    }

    #[test]
    fn media_round_trip_and_traversal_rejection() {
        let d = std::env::temp_dir().join(format!("winrust-luna-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let snap = MediaSnapshot {
            generation: 5, track_key: compute_track_key("app", "A=B\nC", "X\\Y", 60_000),
            title: "A=B\nC".into(), artist: "X\\Y".into(), app_id: "Yandex.Music".into(),
            playing: true, pos_ms: 1500, len_ms: 60_000, at_utc_ms: 99_000,
            can_seek: true, can_prev: true, can_next: false, can_play_pause: true,
            cover_file: "cover1.jpg".into(), output_name: "Headphones".into(),
        };
        save_media_snapshot_in(&d, &snap).unwrap();
        assert_eq!(load_media_snapshot_in(&d), Some(snap.clone()));
        assert!(parse_media("cover_file=../secret.png\n").is_none());
        assert!(save_media_snapshot_in(&d, &MediaSnapshot { cover_file: "a/b.jpg".into(), ..snap }).is_err());
        assert!(media_cover_path("../x.jpg").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
