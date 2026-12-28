//! Single GSMTC snapshot publisher with 80ms burst coalescing and cover art caching for Luna.

use std::sync::{Mutex, OnceLock, atomic::{AtomicU64, Ordering::Relaxed}};
use std::time::{Duration, Instant};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProps;
use winrust_common::luna::{self, assets::is_safe_asset_id, media::{self, MediaSnapshot}, trace::{self, TrackSwitchTrace}};

pub const COALESCE_MS: u64 = 80;
pub const COVER_RETRY_MS: u64 = 800;
const POS_JUMP_MS: i64 = 1500;

/// Coalesces rapid GSMTC event bursts into a single delayed read while preserving the latest generation.
#[derive(Debug, Default)]
pub struct Coalescer { generation: u64, deadline_ms: u64, scheduled: bool, pending_after_run: bool, running: bool, pending_events: u32 }

impl Coalescer {
    pub fn trigger(&mut self, now_ms: u64) -> bool {
        self.generation = self.generation.wrapping_add(1);
        self.pending_events = self.pending_events.saturating_add(1);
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
    pub fn take_coalesced(&mut self) -> u32 {
        std::mem::take(&mut self.pending_events)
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

/// Tracks at most one delayed thumbnail retry per `track_key` (never permanently negative-caching misses).
#[derive(Debug, Default)]
pub struct CoverRetry { key: String, scheduled: bool }

impl CoverRetry {
    pub fn on_miss(&mut self, track_key: &str) -> bool {
        if track_key.is_empty() || self.key == track_key { return false; }
        (self.key, self.scheduled) = (track_key.to_string(), true);
        true
    }
    pub fn begin_retry(&mut self, track_key: &str) -> bool {
        if self.key == track_key && self.scheduled { self.scheduled = false; true } else { false }
    }
    pub fn clear_for(&mut self, track_key: &str) {
        if track_key.is_empty() || self.key == track_key { self.key.clear(); self.scheduled = false; }
    }
}

/// Resolves cover cache state without negative-caching empty bytes or bleeding the prior track's cover (C02).
/// Returns `(cover_file, cache_hit, schedule_retry)`.
pub fn resolve_cover_step(
    cache: &mut Option<(String, Vec<u8>)>, retry: &mut CoverRetry, track_key: &str, file: &str,
    disk_bytes: Option<Vec<u8>>, fetch: impl FnOnce() -> Option<Vec<u8>>,
) -> (String, bool, bool) {
    if cache.as_ref().is_some_and(|(k, b)| k == track_key && !b.is_empty()) { return (file.to_string(), true, false); }
    let disk_hit = disk_bytes.is_some();
    let bytes = disk_bytes.filter(|b| !b.is_empty()).or_else(|| fetch().filter(|b| !b.is_empty()));
    match bytes {
        Some(b) => { *cache = Some((track_key.to_string(), b)); retry.clear_for(track_key); (file.to_string(), disk_hit, false) }
        None => { *cache = None; (String::new(), false, retry.on_miss(track_key)) }
    }
}

/// Decides whether cover art needs to be fetched/decoded from WinRT for `track_key`.
#[cfg(test)]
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
        || p.can_play_pause != next.can_play_pause || p.cover_file != next.cover_file || p.output_name != next.output_name
        || p.pinned_app_id != next.pinned_app_id || p.pinned_missing != next.pinned_missing
        || (p.playback_rate - next.playback_rate).abs() > 0.001 || p.last_error != next.last_error
        || p.sessions != next.sessions;
    changed || (next.pos_ms - p.pos_now_ms(next.at_utc_ms)).abs() >= POS_JUMP_MS
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TraceInput { pub(crate) props_us: u64, pub(crate) cover_us: u64, pub(crate) cover_cache_hit: bool }

fn coalescer() -> &'static Mutex<Coalescer> { static C: OnceLock<Mutex<Coalescer>> = OnceLock::new(); C.get_or_init(|| Mutex::new(Coalescer::default())) }
fn pending_coalesced() -> &'static AtomicU64 { static N: AtomicU64 = AtomicU64::new(0); &N }
fn cover_cache() -> &'static Mutex<Option<(String, Vec<u8>)>> { static CACHE: OnceLock<Mutex<Option<(String, Vec<u8>)>>> = OnceLock::new(); CACHE.get_or_init(|| Mutex::new(None)) }
fn cover_retry() -> &'static Mutex<CoverRetry> { static R: OnceLock<Mutex<CoverRetry>> = OnceLock::new(); R.get_or_init(|| Mutex::new(CoverRetry::default())) }
fn output_cache() -> &'static Mutex<Option<(String, u64)>> { static OUT: OnceLock<Mutex<Option<(String, u64)>>> = OnceLock::new(); OUT.get_or_init(|| Mutex::new(None)) }
fn last_snap() -> &'static Mutex<Option<MediaSnapshot>> { static SNAP: OnceLock<Mutex<Option<MediaSnapshot>>> = OnceLock::new(); SNAP.get_or_init(|| Mutex::new(None)) }
pub(crate) fn invalidate_output_name() { if let Ok(mut g) = output_cache().lock() { *g = None; } }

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

#[cfg(test)]
pub(crate) fn seed_cover_bytes_for_test(track_key: &str, bytes: Vec<u8>) {
    if let Ok(mut g) = cover_cache().lock() { *g = Some((track_key.to_string(), bytes)); }
}

fn schedule_cover_retry(track_key: String) {
    crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        std::thread::sleep(Duration::from_millis(COVER_RETRY_MS));
        if !cover_retry().lock().is_ok_and(|mut r| r.begin_retry(&track_key)) { return; }
        crate::quick::read_media();
        crate::island::notify_media(crate::island::window_hwnd());
    });
}

/// Ensures cover art for `track_key` is cached without re-decoding identical tracks, bleeding old covers (C02),
/// or permanently negative-caching transient missing thumbnails (schedules one 800 ms retry per track).
pub(crate) fn ensure_cover_traced(track_key: &str, p: &MediaProps, trace_on: bool) -> (String, u64, bool) {
    let t0 = trace_on.then(Instant::now);
    let Some(file) = cover_file_for(track_key) else {
        if let Ok(mut g) = cover_cache().lock() { *g = None; }
        if let Ok(mut r) = cover_retry().lock() { r.clear_for(""); }
        return (String::new(), 0, false);
    };
    let path = media::media_cover_path(&file);
    let disk = path.as_ref().and_then(|d| std::fs::read(d).ok()).filter(|b| !b.is_empty());
    let (mut cache, mut retry) = match (cover_cache().lock(), cover_retry().lock()) { (Ok(c), Ok(r)) => (c, r), _ => return (String::new(), 0, false) };
    let (out, hit, sched) = resolve_cover_step(&mut cache, &mut retry, track_key, &file, disk, || {
        let fetched = super::media_cover::read_thumbnail_bytes(p)?;
        if let Some(ref dest) = path { let _ = winrust_common::style::write_atomic_bytes(dest, &fetched); }
        Some(fetched)
    });
    drop((cache, retry));
    if sched { schedule_cover_retry(track_key.to_string()); }
    (out, t0.map_or(0, |t| t.elapsed().as_micros() as u64), hit)
}

/// Ensures cover_file matches `track_key` so an old track's cover can never bleed onto a new track (C02).
fn sanitize_cover(track_key: &str, cover_file: String) -> String {
    if cover_file.is_empty() { return cover_file; }
    match cover_file_for(track_key) { Some(expected) if expected == cover_file => cover_file, _ => String::new() }
}

/// Publishes the current media snapshot atomically and broadcasts `CMD_MEDIA_CHANGED` only on meaningful change.
/// Writes an anonymized trace row only when `media_source::trace_enabled()` is true (zero I/O when off).
pub(crate) fn publish_traced(mut snap: MediaSnapshot, timing: TraceInput) {
    static GEN: AtomicU64 = AtomicU64::new(0);
    snap.cover_file = sanitize_cover(&snap.track_key, snap.cover_file);
    if !snap.track_key.is_empty() && snap.output_name.is_empty() { snap.output_name = current_output_name(snap.at_utc_ms); }
    let mut guard = match last_snap().lock() { Ok(g) => g, Err(_) => return };
    if !should_broadcast(guard.as_ref(), &snap) { return; }
    let trace_on = super::media_source::trace_enabled();
    let t0 = trace_on.then(Instant::now);
    snap.generation = GEN.fetch_add(1, Relaxed) + 1;
    *guard = Some(snap.clone());
    drop(guard);
    let _ = media::save_media_snapshot(&snap);
    luna::broadcast_cmd(luna::CMD_MEDIA_CHANGED);
    if let Some(start) = t0 {
        let publish_us = start.elapsed().as_micros() as u64;
        let coalesced = pending_coalesced().swap(0, Relaxed) as u32;
        let _ = trace::append_trace(&TrackSwitchTrace {
            generation: snap.generation, track_hash8: trace::hash8_of(&snap.track_key),
            events_coalesced: coalesced, props_us: timing.props_us, cover_us: timing.cover_us,
            cover_cache_hit: timing.cover_cache_hit, publish_us,
            total_us: timing.props_us.saturating_add(timing.cover_us).saturating_add(publish_us),
            at_utc_ms: snap.at_utc_ms,
        });
    }
}

/// Publishes an empty stopped snapshot when GSMTC reports no active live session.
pub(crate) fn publish_stopped(snap: MediaSnapshot) { publish_traced(snap, TraceInput::default()); }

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
            let (run, coalesced) = match coalescer().lock() { Ok(mut c) => (c.begin_run(crate::quick::wall_ms()), c.take_coalesced()), Err(_) => return };
            if run.is_none() { continue; }
            if super::media_source::trace_enabled() { pending_coalesced().fetch_add(coalesced as u64, Relaxed); }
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

    #[test]
    fn stress_30_skips_10_natural_10_bursts_coalesce_with_valid_anonymized_trace() {
        let dir = std::env::temp_dir().join(format!("winrust-luna-stress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = Coalescer::default();
        let mut disk = std::collections::HashSet::new();
        let mut cached: Option<String> = None;
        let mut decodes = 0u32;
        let mut rows: Vec<TrackSwitchTrace> = Vec::new();
        let mut now = 10_000u64;
        let mut seq = 0u64;

        let mut flush_event = |now: &mut u64, track_idx: usize, secret_title: &str, burst: u32| {
            let mut spawns = 0u32;
            for _ in 0..burst {
                if c.trigger(*now) { spawns += 1; }
                *now += 5;
            }
            assert_eq!(spawns, 1, "burst of {burst} must spawn 1 worker");
            *now += COALESCE_MS;
            assert!(c.begin_run(*now).is_some());
            let coalesced = c.take_coalesced();
            assert_eq!(coalesced, burst);
            assert!(!c.finish_run(*now));
            let key = media::compute_track_key("Yandex.Music", secret_title, "Private Artist", 180_000 + track_idx as i64);
            let need_decode = should_decode_cover(cached.as_deref(), &key, disk.contains(&key));
            if need_decode { decodes += 1; disk.insert(key.clone()); }
            cached = Some(key.clone());
            seq += 1;
            let row = TrackSwitchTrace {
                generation: seq, track_hash8: trace::hash8_of(&key), events_coalesced: coalesced,
                props_us: 120, cover_us: if need_decode { 800 } else { 15 }, cover_cache_hit: !need_decode,
                publish_us: 60, total_us: if need_decode { 980 } else { 195 }, at_utc_ms: *now,
            };
            trace::append_trace_in(&dir, &row).unwrap();
            rows.push(row);
        };

        // 30 rapid button skips across 6 unique tracks (revisits hit cache: 0 duplicate decodes)
        for i in 0..30 { flush_event(&mut now, i % 6, &format!("SecretSkip{i}"), 1); }
        // 10 natural track switches revisiting the same 6 tracks
        for i in 0..10 { flush_event(&mut now, i % 6, &format!("SecretSkip{}", i % 6), 1); }
        // 10 rapid bursts (5 events each = 50 raw events coalesced into 10 flushes)
        for i in 0..10 { flush_event(&mut now, i % 6, &format!("SecretSkip{}", i % 6), 5); }

        assert_eq!(rows.len(), 50);
        // Unique keys: 30 SecretSkip{0..30} (each unique title) -> 30 decodes; 10 natural + 10 bursts reuse them -> 0 extra decodes
        assert_eq!(decodes, 30, "cached tracks in natural switches and bursts must produce 0 duplicate decodes");
        let csv = std::fs::read_to_string(dir.join("media").join("trace.csv")).unwrap();
        assert!(!csv.contains("SecretSkip") && !csv.contains("Private Artist"));
        let parsed: Vec<TrackSwitchTrace> = csv.lines().skip(1).filter_map(trace::parse_row).collect();
        let stats = trace::summarize_traces(&parsed);
        assert_eq!(stats.count, 50);
        assert!(stats.p50_us <= stats.p95_us && stats.p95_us <= stats.max_us);
        assert_eq!(stats.cover_hit_pct, 40);
        assert_eq!(sanitize_cover("newkey", "cover_oldkey.png".into()), "", "C02: old cover must never bleed onto new track");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_thumbnail_is_retried_once_and_not_negative_cached() {
        let mut cache = Some(("old_track".to_string(), vec![1, 2, 3]));
        let mut retry = CoverRetry::default();
        // Track A misses initially: old cover cleared (C02), NOT negative-cached, schedules one 800 ms retry.
        let r1 = resolve_cover_step(&mut cache, &mut retry, "track_a", "cover_track_a.png", None, || None);
        assert_eq!(r1, (String::new(), false, true));
        assert!(cache.is_none(), "missing thumbnail must NOT be permanently negative-cached");
        // Retry fires and thumbnail is now ready: succeeds and caches.
        assert!(retry.begin_retry("track_a"));
        let r2 = resolve_cover_step(&mut cache, &mut retry, "track_a", "cover_track_a.png", None, || Some(vec![9, 8, 7]));
        assert_eq!(r2, ("cover_track_a.png".to_string(), false, false));
        assert!(cache.as_ref().is_some_and(|(k, b)| k == "track_a" && b == &[9, 8, 7]));
        // Subsequent call hits cache without fetching.
        let r3 = resolve_cover_step(&mut cache, &mut retry, "track_a", "cover_track_a.png", None, || panic!("should hit cache"));
        assert_eq!(r3, ("cover_track_a.png".to_string(), true, false));
        // Track B misses twice: schedules retry on first miss, NOT endlessly; still not negative-cached so a later event works.
        assert_eq!(resolve_cover_step(&mut cache, &mut retry, "track_b", "cover_track_b.png", None, || None), (String::new(), false, true));
        assert_eq!(resolve_cover_step(&mut cache, &mut retry, "track_b", "cover_track_b.png", None, || None), (String::new(), false, false));
        assert!(cache.is_none());
        assert!(!retry.begin_retry("track_a"), "stale retry from previous track must be ignored");
        assert!(retry.begin_retry("track_b"));
        assert_eq!(resolve_cover_step(&mut cache, &mut retry, "track_b", "cover_track_b.png", None, || None), (String::new(), false, false));
        assert_eq!(resolve_cover_step(&mut cache, &mut retry, "track_b", "cover_track_b.png", None, || Some(vec![5, 5])), ("cover_track_b.png".to_string(), false, false));
    }
}
