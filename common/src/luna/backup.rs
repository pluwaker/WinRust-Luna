//! Personal Luna layout backup and factory Luna 05 reset helpers (B01, B02).
use std::{io, path::Path};

use crate::style::write_atomic_bytes;
use super::{
    SCHEMA_VERSION, format_profile, load_in, parse_profile, presets,
    save_in, schema::Profile, update_cache, broadcast, dir,
};

pub const USER_BACKUP_FILE: &str = "profile.user_backup.txt";

pub fn has_user_backup_in(d: &Path) -> bool {
    std::fs::read_to_string(d.join(USER_BACKUP_FILE))
        .ok()
        .and_then(|t| parse_profile(&t).ok())
        .is_some()
}

pub fn has_user_backup() -> bool {
    dir().is_some_and(|d| has_user_backup_in(&d))
}

/// Copies the active Luna profile to `profile.user_backup.txt` without touching user photos/notes/timers.
pub fn backup_user_profile_in(d: &Path) -> io::Result<()> {
    let cur = load_in(d);
    if cur.widgets.is_empty() && !d.join("profile.txt").exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no active luna profile to back up"));
    }
    write_atomic_bytes(&d.join(USER_BACKUP_FILE), format_profile(&cur).as_bytes())
}

pub fn backup_user_profile() -> io::Result<()> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    backup_user_profile_in(&d)
}

/// Backs up the user's current profile and restores factory 11-widget Luna 05 layout (B01).
pub fn restore_luna05_factory_in(d: &Path) -> io::Result<Profile> {
    let cur = load_in(d);
    if d.join("profile.txt").exists() {
        write_atomic_bytes(&d.join(USER_BACKUP_FILE), format_profile(&cur).as_bytes())?;
    }
    let next = Profile {
        schema_version: SCHEMA_VERSION,
        enabled: true,
        profile_id: "luna05".into(),
        clock_widget: cur.clock_widget,
        prev: cur.prev,
        revision: cur.revision + 1,
        widgets: presets::preset_widgets("luna05"),
        stacks: Vec::new(),
    };
    save_in(d, &next)?;
    Ok(next)
}

pub fn restore_luna05_factory() -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let next = restore_luna05_factory_in(&d)?;
    update_cache(&next);
    broadcast();
    Ok(next)
}

/// Restores the saved personal profile backup intact (B02).
pub fn restore_user_backup_in(d: &Path) -> io::Result<Profile> {
    let text = std::fs::read_to_string(d.join(USER_BACKUP_FILE))?;
    let mut restored = parse_profile(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let cur = load_in(d);
    if restored.prev.is_none() { restored.prev = cur.prev; }
    restored.schema_version = SCHEMA_VERSION;
    restored.enabled = true;
    restored.revision = cur.revision.max(restored.revision) + 1;
    save_in(d, &restored)?;
    Ok(restored)
}

pub fn restore_user_backup() -> io::Result<Profile> {
    let d = dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    let next = restore_user_backup_in(&d)?;
    update_cache(&next);
    broadcast();
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Anchor, PrevSnapshot, WidgetInstance, WidgetKind};

    #[test]
    fn b01_b02_backup_factory_luna05_and_restore_personal_layout() {
        let d = std::env::temp_dir().join(format!("winrust-luna-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let snap = PrevSnapshot { style: "normal".into(), floating: false, side: "bottom".into(), bar_opacity: 85, corners: "round".into() };
        let mut p1 = WidgetInstance::new("p1", WidgetKind::Photo, Anchor::Left, 0, 0, 1, 1);
        p1.asset_id = "myphoto.jpg".into();
        let personal = Profile {
            schema_version: SCHEMA_VERSION, enabled: true, profile_id: "luna05".into(),
            clock_widget: true, prev: Some(snap.clone()), revision: 3,
            widgets: vec![
                p1,
                WidgetInstance::new("p2", WidgetKind::Photo, Anchor::Left, 1, 0, 1, 1),
                WidgetInstance::new("p3", WidgetKind::Photo, Anchor::Left, 2, 0, 1, 1),
                WidgetInstance::new("p4", WidgetKind::Photo, Anchor::Left, 0, 1, 1, 1),
                WidgetInstance::new("np", WidgetKind::NowPlaying, Anchor::Right, 0, 0, 2, 1),
            ],
            stacks: Vec::new(),
        };
        save_in(&d, &personal).unwrap();
        assert!(!has_user_backup_in(&d));

        let factory = restore_luna05_factory_in(&d).unwrap();
        assert!(has_user_backup_in(&d));
        assert_eq!(factory.widgets.len(), 11);
        assert_eq!(factory.widgets.iter().filter(|w| w.kind == WidgetKind::Photo).count(), 5);
        assert_eq!(factory.prev, Some(snap.clone()));

        let restored = restore_user_backup_in(&d).unwrap();
        assert_eq!(restored.widgets.len(), 5);
        assert_eq!(restored.widgets[0].asset_id, "myphoto.jpg");
        assert!(restored.widgets.iter().any(|w| w.kind == WidgetKind::NowPlaying));
        assert_eq!(restored.prev, Some(snap));
        let _ = std::fs::remove_dir_all(&d);
    }
}
