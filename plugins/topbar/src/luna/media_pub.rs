//! Single GSMTC snapshot publisher with 80ms burst coalescing and cover art caching for Luna.

use std::sync::{Mutex, OnceLock, atomic::{AtomicU64, Ordering::Relaxed}};
use std::time::Duration;
use windows::core::Interface;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapEncoder};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProps;
use windows::Storage::Streams::{DataReader, IRandomAccessStream, InMemoryRandomAccessStream};
use winrust_common::luna::{self, assets::is_safe_asset_id, media::{self, MediaSnapshot}};

pub const COALESCE_MS: u64 = 80;
const MAX_COVER_BYTES: usize = 4 * 1024 * 1024;
const POS_JUMP_MS: i64 = 1500;

/// Coalesces rapid GSMTC event bursts into a single delayed read while preserving the latest generation.
#[derive(Debug, Default)]
pub struct Coalescer {
    generation: u64,
    deadline_ms: u64,
    scheduled: bool,
    pending_after_run: bool,
    running: bool,
}

impl Coalescer {
    pub fn trigger(&mut self, now_ms: u64) -> bool {
        self.generation = self.generation.wrapping_add(1);
        self.deadline_ms = now_ms.saturating_add(COALESCE_MS);
        if self.running { self.pending_after_run = true; return false; }
        if self.scheduled { return false; }
        self.scheduled = true;
        true
    }
    pub fn wait_ms(&self, now_ms: u64) -> Option<u64> {
        self.scheduled.then(|| self.deadline_ms.saturating_sub(now_ms))
    }
    pub fn begin_run(&mut self, now_ms: u64) -> Option<u64> {
        if !self.scheduled || now_ms < self.deadline_ms { return None; }
        (self.scheduled, self.running, self.pending_after_run) = (false, true, false);
        Some(self.generation)
    }
    pub fn finish_run(&mut self, now_ms: u64) -> bool {
        self.running = false;
        if !self.pending_after_run { return false; }
        (self.pending_after_run, self.scheduled) = (false, true);
        self.deadline_ms = self.deadline_ms.max(now_ms);
        true
    }
    #[cfg(test)]
    pub fn generation(&self) -> u64 { self.generation }
}

/// Decides whether cover art needs to be fetched/decoded from WinRT for `track_key`.
pub fn should_decode_cover(cached_key: Option<&str>, track_key: &str, file_exists: bool) -> bool {
    !track_key.is_empty() && cached_key != Some(track_key) && !file_exists
}

/// Builds a validated `cover_<track_key>.png` filename, rejecting unsafe track keys.
pub fn cover_file_for(track_key: &str) -> Option<String> {
    if track_key.is_empty() || !luna::is_safe_id(track_key) { return None; }
    let name = format!("cover_{track_key}.png");
    is_safe_asset_id(&name).then_some(name)
}

/// Returns `true` when `next` differs meaningfully from `prev` (metadata, state, capabilities, or seek jump).
pub fn should_broadcast(prev: Option<&MediaSnapshot>, next: &MediaSnapshot) -> bool {
    let Some(p) = prev else { return true; };
    let changed = p.track_key != next.track_key || p.title != next.title || p.artist != next.artist
        || p.app_id != next.app_id || p.playing != next.playing || p.len_ms != next.len_ms
        || p.can_seek != next.can_seek || p.can_prev != next.can_prev || p.can_next != next.can_next
        || p.can_play_pause != next.can_play_pause || p.cover_file != next.cover_file || p.output_name != next.output_name;
    changed || (next.pos_ms - p.pos_now_ms(next.at_utc_ms)).abs() >= POS_JUMP_MS
}

fn coalescer() -> &'static Mutex<Coalescer> {
    static C: OnceLock<Mutex<Coalescer>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Coalescer::default()))
}
fn cover_cache() -> &'static Mutex<Option<(String, Vec<u8>)>> {
    static CACHE: OnceLock<Mutex<Option<(String, Vec<u8>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}
fn output_cache() -> &'static Mutex<Option<(String, u64)>> {
    static OUT: OnceLock<Mutex<Option<(String, u64)>>> = OnceLock::new();
    OUT.get_or_init(|| Mutex::new(None))
}
fn last_snap() -> &'static Mutex<Option<MediaSnapshot>> {
    static SNAP: OnceLock<Mutex<Option<MediaSnapshot>>> = OnceLock::new();
    SNAP.get_or_init(|| Mutex::new(None))
}

pub(crate) fn invalidate_output_name() {
    if let Ok(mut g) = output_cache().lock() { *g = None; }
}

fn current_output_name(now_utc_ms: u64) -> String {
    if let Ok(g) = output_cache().lock() {
        if let Some((ref name, at)) = *g {
            if now_utc_ms.saturating_sub(at) < 5_000 { return name.clone(); }
        }
    }
    let name = winrust_common::audio::default_name(false);
    let clean = if name == "—" { String::new() } else { name };
    if let Ok(mut g) = output_cache().lock() { *g = Some((clean.clone(), now_utc_ms)); }
    clean
}

/// Gives temporary read access to cached cover bytes for `track_key` without cloning per frame.
pub(crate) fn with_cover_bytes<R>(track_key: &str, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if track_key.is_empty() { return None; }
    let g = cover_cache().lock().ok()?;
    let (k, bytes) = g.as_ref()?;
    (k == track_key && !bytes.is_empty()).then(|| f(bytes))
}

fn is_png(b: &[u8]) -> bool { b.len() >= 8 && &b[0..8] == b"\x89PNG\r\n\x1a\n" }
fn is_jpeg(b: &[u8]) -> bool { b.len() >= 3 && b[0..3] == [0xFF, 0xD8, 0xFF] }

fn transcode_to_png(src: &IRandomAccessStream) -> Option<Vec<u8>> {
    let decoder = BitmapDecoder::CreateAsync(src).ok()?.join().ok()?;
    let bitmap = decoder.GetSoftwareBitmapAsync().ok()?.join().ok()?;
    let out = InMemoryRandomAccessStream::new().ok()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId().ok()?, &out).ok()?.join().ok()?;
    encoder.SetSoftwareBitmap(&bitmap).ok()?;
    encoder.FlushAsync().ok()?.join().ok()?;
    let size = out.Size().ok()? as usize;
    if size == 0 || size > MAX_COVER_BYTES { return None; }
    let reader = DataReader::CreateDataReader(&out.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()? as usize;
    let mut buf = vec![0u8; loaded];
    reader.ReadBytes(&mut buf).ok()?;
    is_png(&buf).then_some(buf)
}

fn read_thumbnail_bytes(p: &MediaProps) -> Option<Vec<u8>> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > MAX_COVER_BYTES { return None; }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()? as usize;
    let mut buf = vec![0u8; loaded];
    reader.ReadBytes(&mut buf).ok()?;
    if is_png(&buf) { return Some(buf); }
    let _ = stream.Seek(0);
    stream.cast::<IRandomAccessStream>().ok().and_then(|s| transcode_to_png(&s)).or_else(|| is_jpeg(&buf).then_some(buf))
}

/// Ensures cover art for `track_key` is cached on disk and in memory without re-decoding identical tracks.
pub(crate) fn ensure_cover(track_key: &str, p: &MediaProps) -> String {
    let Some(file) = cover_file_for(track_key) else { return String::new(); };
    if let Ok(g) = cover_cache().lock() {
        if let Some((ref k, ref bytes)) = *g {
            if k == track_key { return if bytes.is_empty() { String::new() } else { file }; }
        }
    }
    let path = media::media_cover_path(&file);
    let cached_on_disk = path.as_ref().and_then(|p| std::fs::read(p).ok()).filter(|b| !b.is_empty());
    let cached_key = cover_cache().lock().ok().and_then(|g| g.as_ref().map(|(k, _)| k.clone()));
    let bytes = cached_on_disk.or_else(|| {
        if !should_decode_cover(cached_key.as_deref(), track_key, false) { return None; }
        let fetched = read_thumbnail_bytes(p)?;
        if let Some(ref dest) = path { let _ = winrust_common::style::write_atomic_bytes(dest, &fetched); }
        Some(fetched)
    });
    let has_cover = bytes.is_some();
    if let Ok(mut g) = cover_cache().lock() { *g = Some((track_key.to_string(), bytes.unwrap_or_default())); }
    if has_cover { file } else { String::new() }
}

/// Publishes the current media snapshot atomically and broadcasts `CMD_MEDIA_CHANGED` only on meaningful change.
pub(crate) fn publish(mut snap: MediaSnapshot) {
    static GEN: AtomicU64 = AtomicU64::new(0);
    if !snap.track_key.is_empty() && snap.output_name.is_empty() { snap.output_name = current_output_name(snap.at_utc_ms); }
    let mut guard = match last_snap().lock() { Ok(g) => g, Err(_) => return };
    if !should_broadcast(guard.as_ref(), &snap) { return; }
    snap.generation = GEN.fetch_add(1, Relaxed) + 1;
    *guard = Some(snap.clone());
    drop(guard);
    let _ = media::save_media_snapshot(&snap);
    luna::broadcast_cmd(luna::CMD_MEDIA_CHANGED);
}

/// Publishes an empty stopped snapshot when GSMTC reports no active live session.
pub(crate) fn publish_stopped(at_utc_ms: u64) {
    publish(MediaSnapshot { at_utc_ms, ..MediaSnapshot::default() });
}

/// Schedules a coalesced media read after `COALESCE_MS` (80ms) on at most one worker thread.
pub(crate) fn schedule_refresh(notify_hwnd: isize) {
    let now = crate::quick::wall_ms();
    let should_spawn = match coalescer().lock() { Ok(mut c) => c.trigger(now), Err(_) => return };
    if !should_spawn { return; }
    let started = crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        loop {
            loop {
                let wait = match coalescer().lock() { Ok(c) => c.wait_ms(crate::quick::wall_ms()), Err(_) => return };
                match wait {
                    Some(ms) if ms > 0 => std::thread::sleep(Duration::from_millis(ms)),
                    Some(_) => break,
                    None => return,
                }
            }
            let run = match coalescer().lock() { Ok(mut c) => c.begin_run(crate::quick::wall_ms()), Err(_) => return };
            if run.is_none() { continue; }
            crate::quick::read_media();
            crate::island::notify_media(notify_hwnd);
            if !coalescer().lock().is_ok_and(|mut c| c.finish_run(crate::quick::wall_ms())) { return; }
        }
    });
    if !started {
        if let Ok(mut c) = coalescer().lock() { (c.scheduled, c.running) = (false, false); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_rapid_track_switches_coalesce_and_never_duplicate_cover_decode() {
        let mut c = Coalescer::default();
        let (mut spawns, mut now) = (0u32, 1_000u64);
        for i in 0..30 {
            if c.trigger(now) { spawns += 1; }
            now += 5;
            assert!(c.begin_run(now).is_none(), "skip {i} must stay coalesced");
        }
        assert_eq!(spawns, 1, "30 rapid events must schedule only 1 worker");
        assert_eq!(c.generation(), 30);
        let last_event = 1_000 + 29 * 5;
        assert!(c.begin_run(last_event + COALESCE_MS - 1).is_none());
        let got = c.begin_run(last_event + COALESCE_MS).expect("coalesced flush ready");
        assert_eq!(got, 30);
        assert!(!c.finish_run(last_event + COALESCE_MS));

        let key_a = media::compute_track_key("Yandex.Music", "Track A", "Artist", 180_000);
        let key_b = media::compute_track_key("Yandex.Music", "Track B", "Artist", 200_000);
        let (mut decodes, mut cached, mut disk) = (0u32, None::<String>, std::collections::HashSet::new());
        for key in [&key_a, &key_a, &key_a, &key_b, &key_b, &key_a, &key_a] {
            if should_decode_cover(cached.as_deref(), key, disk.contains(key)) { decodes += 1; disk.insert(key.to_string()); }
            cached = Some(key.to_string());
        }
        assert_eq!(decodes, 2, "only first sight of each unique track decodes cover");
        assert_eq!(cover_file_for("../evil"), None);
        assert!(cover_file_for(&key_a).is_some_and(|f| is_safe_asset_id(&f)));
    }

    #[test]
    fn should_broadcast_skips_unchanged_and_catches_seek_or_state_change() {
        let base = MediaSnapshot {
            track_key: "abc123".into(), title: "Song".into(), artist: "Artist".into(),
            playing: true, pos_ms: 10_000, len_ms: 120_000, at_utc_ms: 1_000,
            can_seek: true, can_prev: true, can_next: true, can_play_pause: true,
            ..MediaSnapshot::default()
        };
        let tick = MediaSnapshot { pos_ms: 11_000, at_utc_ms: 2_000, ..base.clone() };
        assert!(!should_broadcast(Some(&base), &tick));
        assert!(should_broadcast(Some(&base), &MediaSnapshot { pos_ms: 16_000, at_utc_ms: 2_000, ..base.clone() }));
        assert!(should_broadcast(Some(&base), &MediaSnapshot { playing: false, ..tick }));
    }
}
