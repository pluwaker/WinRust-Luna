//! Luna desktop profile storage, atomic snapshot rollback, and IPC broadcast.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, atomic::{AtomicU32, Ordering::Relaxed}},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

use crate::style::{self, Corners, Side, Style, write_atomic_bytes};

pub mod layout;
mod schema;
pub mod tokens;

pub use schema::{ParseError, PrevSnapshot, Profile, SCHEMA_VERSION, format_profile, parse_profile};

const PROFILE_FILE: &str = "profile.txt";
const BACKUP_FILE: &str = "profile.prev.txt";
const CACHE_TTL: Duration = Duration::from_secs(1);

/// `%APPDATA%\WinRust\luna`.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("WinRust").join("luna"))
}

pub fn profile_path() -> Option<PathBuf> { dir().map(|d| d.join(PROFILE_FILE)) }
pub fn backup_path() -> Option<PathBuf> { dir().map(|d| d.join(BACKUP_FILE)) }

fn load_in(d: &Path) -> Profile {
    if let Ok(text) = std::fs::read_to_string(d.join(PROFILE_FILE)) {
        match parse_profile(&text) {
            Ok(p) => return p,
            Err(ParseError::UnsupportedVersion(_)) => return Profile::default(),
            Err(ParseError::Malformed(_)) => {}
        }
    }
    std::fs::read_to_string(d.join(BACKUP_FILE))
        .ok()
        .and_then(|text| parse_profile(&text).ok())
        .unwrap_or_default()
}

fn save_in(d: &Path, p: &Profile) -> io::Result<()> {
    let target = d.join(PROFILE_FILE);
    if let Ok(existing) = std::fs::read_to_string(&target) {
        match parse_profile(&existing) {
            Err(ParseError::UnsupportedVersion(v)) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("refusing to overwrite future luna schema_version {v}"),
                ));
            }
            Ok(_) => write_atomic_bytes(&d.join(BACKUP_FILE), existing.as_bytes())?,
            Err(ParseError::Malformed(_)) => {}
        }
    }
    write_atomic_bytes(&target, format_profile(p).as_bytes())
}

fn cache() -> &'static Mutex<Option<(Profile, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(Profile, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn update_cache(p: &Profile) {
    if let Ok(mut guard) = cache().lock() {
        *guard = Some((p.clone(), Instant::now()));
    }
}

/// Clears the cached profile so the next `load()` or `enabled()` reads from disk.
pub fn reload() {
    if let Ok(mut guard) = cache().lock() {
        *guard = None;
    }
}

/// Loads the active Luna profile (cached for 1 second; safe fallback on corrupt files or future schemas).
pub fn load() -> Profile {
    if let Ok(guard) = cache().lock() {
        if let Some((ref p, at)) = *guard {
            if at.elapsed() < CACHE_TTL { return p.clone(); }
        }
    }
    let p = dir().map(|d| load_in(&d)).unwrap_or_default();
    update_cache(&p);
    p
}

pub fn enabled() -> bool { load().enabled }

fn corners_name(c: Corners) -> &'static str {
    ["", "round", "square"][c as usize % 3]
}

fn parse_corners(s: &str) -> Corners {
    match s.trim() {
        "round" => Corners::Round,
        "square" => Corners::Square,
        _ => Corners::Style,
    }
}

fn capture_snapshot() -> PrevSnapshot {
    PrevSnapshot {
        style: style::bar_style().name().to_string(),
        floating: style::floating(),
        side: style::side().name().to_string(),
        bar_opacity: style::bar_opacity(),
        corners: corners_name(style::corners()).to_string(),
    }
}

fn enable_in(d: &Path, profile_id: &str, snap: PrevSnapshot) -> io::Result<Profile> {
    let id = profile_id.trim();
    if id.is_empty() || id.contains(['\n', '\r', '=']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id"));
    }
    let existing = load_in(d);
    let prev = if existing.enabled && existing.prev.is_some() { existing.prev } else { Some(snap) };
    let next = Profile {
        schema_version: SCHEMA_VERSION,
        enabled: true,
        profile_id: id.to_string(),
        clock_widget: existing.clock_widget,
        prev,
    };
    save_in(d, &next)?;
    Ok(next)
}

/// Enables Luna while preserving the user's prior look snapshot (never overwriting an existing pre-Luna snapshot).
pub fn enable_with_snapshot(profile_id: &str) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let next = enable_in(&d, profile_id, capture_snapshot())?;
    update_cache(&next);
    broadcast();
    Ok(next)
}

/// Disables Luna and restores the saved pre-Luna look snapshot, propagating any write errors.
pub fn disable_and_restore() -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let mut cur = load_in(&d);
    if let Some(prev) = cur.prev.take() {
        style::try_set_style(Style::parse(&prev.style))?;
        if prev.side.trim().is_empty() { style::reset_side(); } else { style::try_set_side(Side::parse(&prev.side))?; }
        style::try_set_bar_opacity(prev.bar_opacity)?;
        style::try_set_corners(parse_corners(&prev.corners))?;
        style::set_floating(prev.floating);
    }
    cur.enabled = false;
    cur.schema_version = SCHEMA_VERSION;
    save_in(&d, &cur)?;
    update_cache(&cur);
    style::broadcast();
    broadcast();
    Ok(cur)
}

/// Toggles the M1 clock card and persists the choice atomically.
pub fn set_clock_widget(on: bool) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let mut cur = load_in(&d);
    cur.clock_widget = on;
    cur.schema_version = SCHEMA_VERSION;
    save_in(&d, &cur)?;
    update_cache(&cur);
    broadcast();
    Ok(cur)
}

/// Registered broadcast message `WinRustLunaChanged` notifying shell processes to reload Luna state.
pub fn msg() -> u32 {
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let name: Vec<u16> = "WinRustLunaChanged\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(name.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

pub fn broadcast() {
    let m = msg();
    if m != 0 {
        unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("winrust-luna-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn sample_snap() -> PrevSnapshot {
        PrevSnapshot { style: "normal".into(), floating: false, side: "bottom".into(), bar_opacity: 85, corners: "round".into() }
    }

    #[test]
    fn corrupt_profile_falls_back_to_backup_and_future_is_not_overwritten() {
        let d = temp_dir("fallback");
        let first = enable_in(&d, "luna05", sample_snap()).unwrap();
        assert!(first.enabled);
        let second = enable_in(&d, "luna06", PrevSnapshot { style: "oxid".into(), ..sample_snap() }).unwrap();
        assert_eq!(second.profile_id, "luna06");
        // Original pre-Luna snapshot is preserved when re-enabling.
        assert_eq!(second.prev, Some(sample_snap()));
        assert_eq!(parse_profile(&std::fs::read_to_string(d.join(BACKUP_FILE)).unwrap()).unwrap(), first);

        // Corrupt primary falls back to backup.
        std::fs::write(d.join(PROFILE_FILE), "not=valid\n").unwrap();
        assert_eq!(load_in(&d), first);

        // Future schema version is neither trusted nor overwritten.
        let future = "schema_version=2\nenabled=1\nprofile_id=future\n";
        std::fs::write(d.join(PROFILE_FILE), future).unwrap();
        assert!(!load_in(&d).enabled);
        assert!(save_in(&d, &first).is_err());
        assert_eq!(std::fs::read_to_string(d.join(PROFILE_FILE)).unwrap(), future);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_profile_id_and_leftover_tmp_checks() {
        let d = temp_dir("invalid");
        assert!(enable_in(&d, "   ", sample_snap()).is_err());
        assert!(enable_in(&d, "bad=id", sample_snap()).is_err());
        enable_in(&d, "luna05", sample_snap()).unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
