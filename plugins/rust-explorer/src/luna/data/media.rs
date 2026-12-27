//! Unified media snapshot reader, bound local LRC/TXT cache, and optional LRCLIB fetcher.
use std::{
    cell::RefCell, collections::HashSet, os::windows::process::CommandExt,
    path::PathBuf, process::Command, sync::mpsc::{self, Receiver},
};
use winrust_common::luna::{lyrics::{self, LyricsData, LyricsSource}, media::{self, MediaSnapshot}};
use super::{media_cover, photo_cache::CachedPhoto, weather, weather_json::{self, Json}};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LyricsStatus {
    Idle,
    Loading,
    Found { data: LyricsData, from_lrclib: bool },
    NotFound,
    NetworkError,
}

#[derive(Debug)]
enum FetchOutcome {
    Found(LyricsData, String),
    NotFound,
    NetworkError,
}

struct FetchResult { epoch: u64, track_key: String, outcome: FetchOutcome }

struct MediaRuntime {
    loaded_once: bool,
    snap: Option<MediaSnapshot>,
    source: LyricsSource,
    epoch: u64,
    active_track_key: String,
    lyrics: LyricsStatus,
    lrclib_misses: HashSet<String>,
    rx: Option<Receiver<FetchResult>>,
}

impl MediaRuntime {
    fn new() -> Self {
        Self {
            loaded_once: false, snap: None, source: LyricsSource::LocalThenLrclib,
            epoch: 0, active_track_key: String::new(), lyrics: LyricsStatus::Idle,
            lrclib_misses: HashSet::new(), rx: None,
        }
    }
}

thread_local! { static STATE: RefCell<MediaRuntime> = RefCell::new(MediaRuntime::new()); }

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

fn classify_http_response(ok: bool, raw: &str) -> FetchOutcome {
    if !ok { return FetchOutcome::NetworkError; }
    let Some((body, code_str)) = raw.rsplit_once('\n') else { return FetchOutcome::NetworkError; };
    let Ok(code) = code_str.trim().parse::<u16>() else { return FetchOutcome::NetworkError; };
    if code == 404 { return FetchOutcome::NotFound; }
    if !(200..300).contains(&code) { return FetchOutcome::NetworkError; }
    parse_lrclib_json(body).map_or(FetchOutcome::NotFound, |(d, r)| FetchOutcome::Found(d, r))
}

fn curl_lrclib(title: &str, artist: &str, len_ms: i64) -> FetchOutcome {
    let mut url = format!("https://lrclib.net/api/get?track_name={}&artist_name={}", url_encode(title), url_encode(artist));
    if len_ms >= 1_000 { url.push_str(&format!("&duration={}", len_ms / 1_000)); }
    let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\curl.exe");
    let Ok(out) = Command::new(curl)
        .args(["-sSLg", "--max-redirs", "0", "--max-time", "8", "--proto", "=https", "-w", "\n%{http_code}", &url])
        .creation_flags(CREATE_NO_WINDOW).output()
    else { return FetchOutcome::NetworkError; };
    let Ok(text) = String::from_utf8(out.stdout) else { return FetchOutcome::NetworkError; };
    classify_http_response(out.status.success(), &text)
}

pub(crate) fn parse_lrclib_json(payload: &str) -> Option<(LyricsData, String)> {
    let root = weather_json::parse(payload)?;
    let synced = root.get("syncedLyrics").and_then(Json::as_str).unwrap_or("");
    if let Some(data) = lyrics::parse_lrc_or_txt(synced) {
        if matches!(data, LyricsData::Synced(_)) { return Some((data, synced.to_string())); }
    }
    let plain = root.get("plainLyrics").and_then(Json::as_str).unwrap_or("");
    lyrics::parse_lrc_or_txt(plain).map(|d| (d, plain.to_string()))
}

fn ensure_lyrics_for_current(s: &mut MediaRuntime) -> bool {
    let Some(snap) = s.snap.clone().filter(|m| !m.title.trim().is_empty()) else {
        s.active_track_key.clear();
        s.epoch = s.epoch.wrapping_add(1);
        s.rx = None;
        let changed = s.lyrics != LyricsStatus::Idle;
        s.lyrics = LyricsStatus::Idle;
        return changed;
    };
    let key = if snap.track_key.is_empty() {
        media::compute_track_key(&snap.app_id, &snap.title, &snap.artist, snap.len_ms)
    } else { snap.track_key.clone() };
    if key == s.active_track_key && !matches!(s.lyrics, LyricsStatus::Idle) { return false; }
    s.active_track_key = key.clone();
    s.epoch = s.epoch.wrapping_add(1);
    let epoch = s.epoch;
    s.rx = None;

    if let Some(raw) = lyrics::load_bound_lyrics(&key) {
        if let Some(data) = lyrics::parse_lrc_or_txt(&raw) {
            s.lyrics = LyricsStatus::Found { data, from_lrclib: false };
            return true;
        }
    }
    if s.source == LyricsSource::LocalThenLrclib && !s.lrclib_misses.contains(&key) {
        s.lyrics = LyricsStatus::Loading;
        let (tx, rx) = mpsc::channel();
        s.rx = Some(rx);
        let (title, artist, len_ms) = (snap.title, snap.artist, snap.len_ms);
        std::thread::spawn(move || {
            let _ = tx.send(FetchResult { epoch, track_key: key, outcome: curl_lrclib(&title, &artist, len_ms) });
        });
        return true;
    }
    s.lyrics = LyricsStatus::NotFound;
    true
}

/// Reloads `state.txt` from disk, checks lyrics bindings / LRCLIB, and returns `true` if UI state changed.
pub(crate) fn reload() -> bool {
    let next_snap = media::load_media_snapshot();
    let next_src = lyrics::load_lyrics_source();
    STATE.with_borrow_mut(|s| {
        let mut changed = !s.loaded_once || s.source != next_src;
        s.loaded_once = true;
        s.source = next_src;
        if s.snap != next_snap {
            let prev_cover = s.snap.as_ref().map(|m| m.cover_file.as_str()).unwrap_or("");
            let next_cover = next_snap.as_ref().map(|m| m.cover_file.as_str()).unwrap_or("");
            if prev_cover != next_cover { media_cover::clear(); }
            s.snap = next_snap;
            changed = true;
        }
        changed | ensure_lyrics_for_current(s)
    })
}

/// Lazily loads the initial media snapshot and lyrics state without draining async cover/LRCLIB completions.
pub(crate) fn ensure_loaded() {
    STATE.with_borrow_mut(|s| {
        if !s.loaded_once {
            s.source = lyrics::load_lyrics_source();
            s.snap = media::load_media_snapshot();
            s.loaded_once = true;
            let _ = ensure_lyrics_for_current(s);
        }
    });
}

/// Polls completed LRCLIB and cover decode background jobs without blocking or spinning.
pub(crate) fn poll_async() -> bool {
    let mut changed = media_cover::poll_ready();
    STATE.with_borrow_mut(|s| {
        if !s.loaded_once {
            s.source = lyrics::load_lyrics_source();
            s.snap = media::load_media_snapshot();
            s.loaded_once = true;
            if ensure_lyrics_for_current(s) { changed = true; }
        }
        if let Some(rx) = s.rx.as_ref() {
            if let Ok(res) = rx.try_recv() {
                s.rx = None;
                if res.epoch == s.epoch && res.track_key == s.active_track_key {
                    match res.outcome {
                        FetchOutcome::Found(data, raw) => {
                            let _ = lyrics::save_bound_lyrics(&res.track_key, &raw);
                            s.lyrics = LyricsStatus::Found { data, from_lrclib: true };
                        }
                        FetchOutcome::NotFound => {
                            s.lrclib_misses.insert(res.track_key);
                            s.lyrics = LyricsStatus::NotFound;
                        }
                        FetchOutcome::NetworkError => {
                            s.lyrics = LyricsStatus::NetworkError;
                        }
                    }
                    changed = true;
                }
            }
        }
    });
    changed
}

pub(crate) fn snapshot() -> Option<MediaSnapshot> { STATE.with_borrow(|s| s.snap.clone()) }
pub(crate) fn lyrics_status() -> LyricsStatus { STATE.with_borrow(|s| s.lyrics.clone()) }
pub(crate) fn lyrics_source() -> LyricsSource { STATE.with_borrow(|s| s.source) }
pub(crate) fn active_track_key() -> String { STATE.with_borrow(|s| s.active_track_key.clone()) }

pub(crate) fn set_lyrics_source(src: LyricsSource) {
    let _ = lyrics::save_lyrics_source(src);
    STATE.with_borrow_mut(|s| {
        s.source = src;
        if src == LyricsSource::LocalThenLrclib { s.lrclib_misses.clear(); }
        if matches!(s.lyrics, LyricsStatus::NotFound | LyricsStatus::NetworkError | LyricsStatus::Idle | LyricsStatus::Loading) {
            let key = s.active_track_key.clone();
            s.active_track_key.clear();
            let _ = ensure_lyrics_for_current(s);
            if s.active_track_key.is_empty() { s.active_track_key = key; }
        }
    });
}

#[allow(dead_code)]
pub(crate) fn import_lrc_text(track_key: &str, raw: &str) -> Result<LyricsData, String> {
    let data = lyrics::parse_lrc_or_txt(raw).ok_or_else(|| "empty or invalid lyrics".to_string())?;
    lyrics::save_bound_lyrics(track_key, raw).map_err(|e| e.to_string())?;
    STATE.with_borrow_mut(|s| {
        s.lrclib_misses.remove(track_key);
        if s.active_track_key == track_key {
            s.epoch = s.epoch.wrapping_add(1);
            s.rx = None;
            s.lyrics = LyricsStatus::Found { data: data.clone(), from_lrclib: false };
        }
    });
    Ok(data)
}

pub(crate) fn current_cover(w: u32, h: u32) -> Option<CachedPhoto> {
    let file = STATE.with_borrow(|s| s.snap.as_ref().map(|m| m.cover_file.clone()).unwrap_or_default());
    media_cover::get_or_request(&file, w, h)
}

pub(crate) fn current_pos_ms() -> i64 {
    let now = weather::now_utc_ms();
    STATE.with_borrow(|s| s.snap.as_ref().map(|m| m.pos_now_ms(now)).unwrap_or(0))
}

pub(crate) fn format_time_ms(ms: i64) -> String {
    let total = ms.max(0) / 1000;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrclib_prefers_synced_and_falls_back_to_plain() {
        let j1 = r#"{"syncedLyrics":"[00:01.00]Line A\n[00:05.00]Line B","plainLyrics":"Plain"}"#;
        let (d1, raw1) = parse_lrclib_json(j1).unwrap();
        assert!(matches!(d1, LyricsData::Synced(ref l) if l.len() == 2));
        assert!(raw1.contains("[00:01.00]"));

        let j2 = r#"{"syncedLyrics":null,"plainLyrics":"Hello\nWorld"}"#;
        let (d2, _) = parse_lrclib_json(j2).unwrap();
        assert!(matches!(d2, LyricsData::Plain(ref l) if l.len() == 2));

        assert!(parse_lrclib_json(r#"{"syncedLyrics":"","plainLyrics":"  "}"#).is_none());
        assert_eq!(format_time_ms(65_000), "1:05");
        assert_eq!(format_time_ms(3_661_000), "1:01:01");
    }

    #[test]
    fn a01_a04_classifies_http_404_vs_network_error() {
        assert!(matches!(classify_http_response(true, r#"{"plainLyrics":"Hi"}"#.to_string().as_str()), FetchOutcome::NetworkError));
        assert!(matches!(classify_http_response(false, "\n000"), FetchOutcome::NetworkError));
        assert!(matches!(classify_http_response(true, "server err\n502"), FetchOutcome::NetworkError));
        assert!(matches!(classify_http_response(true, "missing\n404"), FetchOutcome::NotFound));
        assert!(matches!(classify_http_response(true, "{\"plainLyrics\":\"\"}\n200"), FetchOutcome::NotFound));
        assert!(matches!(classify_http_response(true, "{\"plainLyrics\":\"Line\"}\n200"), FetchOutcome::Found(..)));
    }
}
