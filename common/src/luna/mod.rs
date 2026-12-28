//! Luna desktop profile storage, atomic snapshot rollback, revisioned commits, and IPC broadcast.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, atomic::{AtomicU32, Ordering::Relaxed}},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

use crate::style::{self, Corners, Side, Style, write_atomic_bytes};

pub mod anim;
pub mod assets;
#[cfg(feature = "audio")]
pub mod audio_capture;
pub mod audio_fft;
pub mod backup;
pub mod builder;
pub mod free_layout;
pub mod glass_lens;
#[cfg(test)] mod glass_lens_test;
pub mod grid;
pub mod grid_ops;
pub mod island_state;
pub mod layout;
pub mod lyrics;
pub mod lyrics_karaoke;
pub mod media;
pub mod media_prefs;
pub mod presets;
pub mod profiles;
mod schema;
mod schema_widget;
pub mod stacks;
pub mod store;
mod store_notes;
mod store_timer;
mod store_weather;
pub mod text_tools;
mod text_tools_json;
pub mod tokens;
pub mod trace;

pub use grid::StackSelect;
pub use schema::{Anchor, GRID_ROWS, LEFT_COLS, ParseError, PrevSnapshot, Profile, RIGHT_COLS, SCHEMA_VERSION, WidgetInstance, WidgetKind, format_profile, is_safe_id, parse_profile, validate_no_overlap};
pub use stacks::{MAX_STACK_MEMBERS, StackGroup};

const PROFILE_FILE: &str = "profile.txt";
const BACKUP_FILE: &str = "profile.prev.txt";
const CACHE_TTL: Duration = Duration::from_secs(1);

pub const CMD_RELOAD: usize = 0;
pub const CMD_EDIT_ENTER: usize = 1;
pub const CMD_GALLERY_OPEN: usize = 2;
pub const CMD_MEDIA_CHANGED: usize = 3;
pub const CMD_EDIT_STATE: usize = 4;
pub const CMD_MEDIA_PREV: usize = 10;
pub const CMD_MEDIA_PLAY_PAUSE: usize = 11;
pub const CMD_MEDIA_NEXT: usize = 12;
pub const CMD_MEDIA_SEEK: usize = 13;
pub const CMD_MEDIA_OPEN_SOURCE: usize = 14;
pub const CMD_MEDIA_NEXT_OUTPUT: usize = 15;
pub const CMD_MEDIA_PIN_SOURCE: usize = 16;
pub const CMD_TIMER_DONE: usize = 17;

/// `%APPDATA%\WinRust\luna`.
pub fn dir() -> Option<PathBuf> { std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("WinRust").join("luna")) }

pub fn profile_path() -> Option<PathBuf> { dir().map(|d| d.join(PROFILE_FILE)) }
pub fn backup_path() -> Option<PathBuf> { dir().map(|d| d.join(BACKUP_FILE)) }
fn saved_profile_path(d: &Path, profile_id: &str) -> PathBuf { d.join("profiles").join(format!("{profile_id}.txt")) }

pub(super) fn load_in(d: &Path) -> Profile {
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

pub(super) fn save_in(d: &Path, p: &Profile) -> io::Result<()> {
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
    let text = format_profile(p);
    write_atomic_bytes(&target, text.as_bytes())?;
    if is_safe_id(&p.profile_id) {
        write_atomic_bytes(&saved_profile_path(d, &p.profile_id), text.as_bytes())?;
    }
    Ok(())
}

fn cache() -> &'static Mutex<Option<(Profile, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(Profile, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub(super) fn update_cache(p: &Profile) {
    if let Ok(mut guard) = cache().lock() { *guard = Some((p.clone(), Instant::now())); }
}

pub fn reload() {
    if let Ok(mut guard) = cache().lock() { *guard = None; }
}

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

fn corners_name(c: Corners) -> &'static str { ["", "round", "square"][c as usize % 3] }
fn parse_corners(s: &str) -> Corners {
    match s.trim() { "round" => Corners::Round, "square" => Corners::Square, _ => Corners::Style }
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

fn load_profile_widgets(d: &Path, profile_id: &str) -> Vec<WidgetInstance> {
    std::fs::read_to_string(saved_profile_path(d, profile_id))
        .ok()
        .and_then(|t| parse_profile(&t).ok())
        .map(|p| p.widgets)
        .filter(|ws| !ws.is_empty())
        .unwrap_or_else(|| presets::preset_widgets(profile_id))
}

fn enable_in(d: &Path, profile_id: &str, snap: PrevSnapshot) -> io::Result<Profile> {
    let id = profile_id.trim();
    if !is_safe_id(id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id")); }
    let existing = load_in(d);
    let prev = if existing.enabled && existing.prev.is_some() { existing.prev } else { Some(snap) };
    let widgets = if existing.profile_id == id && !existing.widgets.is_empty() {
        existing.widgets
    } else {
        load_profile_widgets(d, id)
    };
    let next = Profile {
        schema_version: SCHEMA_VERSION, enabled: true, profile_id: id.to_string(),
        clock_widget: existing.clock_widget, prev, revision: existing.revision + 1, widgets,
        stacks: if existing.profile_id == id { existing.stacks } else { Vec::new() },
    };
    save_in(d, &next)?;
    Ok(next)
}

pub fn enable_with_snapshot(profile_id: &str) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let next = enable_in(&d, profile_id, capture_snapshot())?;
    update_cache(&next);
    broadcast();
    Ok(next)
}

/// Switches between profiles (e.g. `"luna05"` / `"aurora"` / `"pulse"`), preserving `prev` and layouts (B04).
pub fn switch_profile(profile_id: &str) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let next = profiles::switch_profile_in(&d, profile_id, Some(capture_snapshot()))?;
    update_cache(&next);
    broadcast();
    Ok(next)
}

fn commit_draft_in(d: &Path, draft: &Profile) -> io::Result<Profile> {
    if !is_safe_id(&draft.profile_id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id")); }
    let cur = load_in(d);
    if draft.revision != cur.revision { return Err(io::Error::other("profile revision conflict")); }
    stacks::validate_stacks(&draft.stacks, &draft.widgets).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    stacks::validate_no_overlap_with_stacks(&draft.widgets, &draft.stacks).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    for w in &draft.widgets {
        if !w.asset_id.is_empty() && !assets::is_safe_asset_id(&w.asset_id) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe asset_id"));
        }
    }
    let mut committed = draft.clone();
    committed.schema_version = SCHEMA_VERSION;
    committed.revision = cur.revision + 1;
    save_in(d, &committed)?;
    Ok(committed)
}

/// Validates and atomically commits a draft profile, checking revision conflicts (B06, B14).
pub fn commit_draft(profile: &Profile) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let committed = commit_draft_in(&d, profile)?;
    update_cache(&committed);
    broadcast();
    Ok(committed)
}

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
    cur.revision += 1;
    save_in(&d, &cur)?;
    update_cache(&cur);
    style::broadcast();
    broadcast();
    Ok(cur)
}

pub fn set_clock_widget(on: bool) -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let mut cur = load_in(&d);
    cur.clock_widget = on;
    cur.schema_version = SCHEMA_VERSION;
    cur.revision += 1;
    save_in(&d, &cur)?;
    update_cache(&cur);
    broadcast();
    Ok(cur)
}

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

pub fn broadcast() { broadcast_cmd(CMD_RELOAD); }

pub fn broadcast_cmd(cmd: usize) { broadcast_cmd_lp(cmd, 0); }

pub fn broadcast_cmd_lp(cmd: usize, lp: isize) {
    let m = msg();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, cmd, lp) }; }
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
        assert!(first.enabled && first.widgets.len() == 11);
        let second = enable_in(&d, "aurora", PrevSnapshot { style: "oxid".into(), ..sample_snap() }).unwrap();
        assert_eq!((second.profile_id.as_str(), second.widgets.len(), second.prev), ("aurora", 5, Some(sample_snap())));
        assert_eq!(parse_profile(&std::fs::read_to_string(d.join(BACKUP_FILE)).unwrap()).unwrap(), first);
        std::fs::write(d.join(PROFILE_FILE), "not=valid\n").unwrap();
        assert_eq!(load_in(&d), first);
        let future = "schema_version=99\nenabled=1\nprofile_id=future\n";
        std::fs::write(d.join(PROFILE_FILE), future).unwrap();
        assert!(!load_in(&d).enabled);
        assert!(save_in(&d, &first).is_err());
        assert_eq!(std::fs::read_to_string(d.join(PROFILE_FILE)).unwrap(), future);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn commit_draft_enforces_revision_overlap_and_preserves_per_profile_layouts() {
        let d = temp_dir("commit");
        let mut p = enable_in(&d, "luna05", sample_snap()).unwrap();
        p.widgets[0].asset_id = "angel.jpg".into();
        let committed = commit_draft_in(&d, &p).unwrap();
        assert_eq!(committed.revision, p.revision + 1);
        assert!(commit_draft_in(&d, &p).is_err()); // stale revision rejected
        let mut bad = committed.clone();
        bad.widgets[1].col = 0; bad.widgets[1].row = 0; // overlaps angel
        assert!(commit_draft_in(&d, &bad).is_err());
        let _ = enable_in(&d, "aurora", sample_snap()).unwrap();
        let back = enable_in(&d, "luna05", sample_snap()).unwrap();
        assert_eq!(back.widgets[0].asset_id, "angel.jpg");
        let _ = std::fs::remove_dir_all(&d);
    }
}
