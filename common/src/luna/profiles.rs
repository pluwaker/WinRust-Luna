//! Profile manager (list/duplicate/rename/delete/sanitized export/safe import) (B14, C12).
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};

use crate::style::write_atomic_bytes;
use super::{
    SCHEMA_VERSION, assets::is_safe_asset_id, format_profile, is_safe_id, load_in, parse_profile,
    presets, save_in, saved_profile_path, schema::{PrevSnapshot, Profile, WidgetKind},
    schema_widget::{escape_val, unescape_val}, stacks,
};

pub const BUILTIN_PROFILES: &[&str] = &["luna05", "aurora", "pulse"];
const NAMES_FILE: &str = "names.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub active: bool,
    pub widget_count: usize,
}

pub fn is_builtin(profile_id: &str) -> bool {
    BUILTIN_PROFILES.contains(&profile_id.trim())
}

fn names_path(d: &Path) -> PathBuf { d.join("profiles").join(NAMES_FILE) }

fn load_names(d: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(names_path(d)) else { return map; };
    for raw in text.lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        let id = k.trim();
        if is_safe_id(id) { map.insert(id.to_string(), unescape_val(v.trim())); }
    }
    map
}

fn save_names(d: &Path, map: &BTreeMap<String, String>) -> io::Result<()> {
    let mut out = String::new();
    for (k, v) in map { out.push_str(&format!("{k}={}\n", escape_val(v))); }
    write_atomic_bytes(&names_path(d), out.as_bytes())
}

fn default_display_name(id: &str) -> String {
    match id {
        "luna05" => "Luna 05".into(),
        "aurora" => "Aurora".into(),
        "pulse" => "Пульс".into(),
        other => other.to_string(),
    }
}

pub fn list_profiles_in(d: &Path) -> Vec<ProfileMeta> {
    let active_id = load_in(d).profile_id;
    let names = load_names(d);
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for &id in BUILTIN_PROFILES {
        let count = std::fs::read_to_string(saved_profile_path(d, id))
            .ok().and_then(|t| parse_profile(&t).ok())
            .map(|p| p.widgets.len())
            .unwrap_or_else(|| presets::preset_widgets(id).len());
        seen.insert(id.to_string(), count);
    }
    if let Ok(rd) = std::fs::read_dir(d.join("profiles")) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("txt") { continue; }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue; };
            if stem == "names" || !is_safe_id(stem) || seen.contains_key(stem) { continue; }
            if let Ok(text) = std::fs::read_to_string(&p) {
                if let Ok(parsed) = parse_profile(&text) { seen.insert(stem.to_string(), parsed.widgets.len()); }
            }
        }
    }
    seen.into_iter().map(|(id, widget_count)| {
        let name = names.get(&id).cloned().unwrap_or_else(|| default_display_name(&id));
        ProfileMeta { builtin: is_builtin(&id), active: id == active_id, id, name, widget_count }
    }).collect()
}

pub fn switch_profile_in(d: &Path, profile_id: &str, snap: Option<PrevSnapshot>) -> io::Result<Profile> {
    let id = profile_id.trim();
    if !is_safe_id(id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id")); }
    let existing = load_in(d);
    let prev = if existing.enabled && existing.prev.is_some() { existing.prev } else { snap };
    let loaded = std::fs::read_to_string(saved_profile_path(d, id)).ok().and_then(|t| parse_profile(&t).ok());
    let (widgets, stack_groups) = match loaded {
        Some(p) if !p.widgets.is_empty() => (p.widgets, p.stacks),
        _ => (presets::preset_widgets(id), Vec::new()),
    };
    let next = Profile {
        schema_version: SCHEMA_VERSION, enabled: true, profile_id: id.to_string(),
        clock_widget: existing.clock_widget, prev, revision: existing.revision + 1,
        widgets, stacks: stack_groups,
    };
    save_in(d, &next)?;
    Ok(next)
}

pub fn duplicate_profile_in(d: &Path, src_id: &str, new_id: &str, new_name: &str) -> io::Result<Profile> {
    let (src_id, new_id) = (src_id.trim(), new_id.trim());
    if !is_safe_id(src_id) || !is_safe_id(new_id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id"));
    }
    if is_builtin(new_id) || saved_profile_path(d, new_id).exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "profile already exists"));
    }
    let mut base = std::fs::read_to_string(saved_profile_path(d, src_id))
        .ok().and_then(|t| parse_profile(&t).ok())
        .unwrap_or_else(|| Profile { profile_id: src_id.to_string(), widgets: presets::preset_widgets(src_id), ..Profile::default() });
    base.profile_id = new_id.to_string();
    base.schema_version = SCHEMA_VERSION;
    base.revision = 1;
    write_atomic_bytes(&saved_profile_path(d, new_id), format_profile(&base).as_bytes())?;
    let name = new_name.trim();
    if !name.is_empty() { rename_profile_in(d, new_id, name)?; }
    Ok(base)
}

/// Renames a profile's display label while keeping its `profile_id` strictly immutable.
pub fn rename_profile_in(d: &Path, id: &str, new_name: &str) -> io::Result<()> {
    let id = id.trim();
    let name = new_name.trim();
    if !is_safe_id(id) || name.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile id or name"));
    }
    let mut names = load_names(d);
    names.insert(id.to_string(), name.to_string());
    save_names(d, &names)
}

/// Deletes a custom profile (built-ins protected); switches active profile to `"luna05"` if active.
pub fn delete_profile_in(d: &Path, id: &str) -> io::Result<Option<Profile>> {
    let id = id.trim();
    if !is_safe_id(id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile_id")); }
    if is_builtin(id) { return Err(io::Error::new(io::ErrorKind::PermissionDenied, "cannot delete built-in profile")); }
    let path = saved_profile_path(d, id);
    if path.exists() { std::fs::remove_file(path)?; }
    let mut names = load_names(d);
    if names.remove(id).is_some() { save_names(d, &names)?; }
    let cur = load_in(d);
    if cur.profile_id == id {
        Ok(Some(switch_profile_in(d, "luna05", cur.prev)?))
    } else {
        Ok(None)
    }
}

/// Produces a sanitized shareable profile text stripping personal `asset_id`, notes, LRC, and coordinates (B14).
pub fn export_profile_sanitized(p: &Profile) -> String {
    let mut clean = p.clone();
    clean.prev = None;
    for w in &mut clean.widgets {
        w.asset_id.clear();
        w.crop_x = 50;
        w.crop_y = 50;
        w.zoom = 100;
        w.title.clear();
        if matches!(w.kind, WidgetKind::Notes | WidgetKind::Lyrics) {
            w.content_id.clear();
        }
    }
    format_profile(&clean)
}

fn next_import_id(d: &Path, hint: &str) -> String {
    let stem: String = hint.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(32).collect();
    let base = if stem.is_empty() || is_builtin(&stem) { "imported" } else { &stem };
    let mut n = 1usize;
    loop {
        let cand = format!("{base}-imp-{n}");
        if is_safe_id(&cand) && !saved_profile_path(d, &cand).exists() { return cand; }
        n += 1;
    }
}

/// Safely imports an external profile text under a new safe ID, rejecting future schemas, traversal, and unsafe asset IDs (B14).
pub fn import_profile_safe_in(d: &Path, text: &str, requested_id: Option<&str>) -> io::Result<Profile> {
    let mut parsed = parse_profile(text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    for w in &parsed.widgets {
        if !w.asset_id.is_empty() && !is_safe_asset_id(&w.asset_id) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe asset_id"));
        }
    }
    stacks::validate_stacks(&parsed.stacks, &parsed.widgets).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    stacks::validate_no_overlap_with_stacks(&parsed.widgets, &parsed.stacks).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let safe_id = match requested_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) if is_safe_id(id) && !is_builtin(id) => id.to_string(),
        Some(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid import profile_id")),
        None => next_import_id(d, &parsed.profile_id),
    };
    parsed.profile_id = safe_id.clone();
    parsed.schema_version = SCHEMA_VERSION;
    parsed.prev = None;
    parsed.revision = 1;
    write_atomic_bytes(&saved_profile_path(d, &safe_id), format_profile(&parsed).as_bytes())?;
    Ok(parsed)
}

pub fn list_profiles() -> Vec<ProfileMeta> { super::dir().map(|d| list_profiles_in(&d)).unwrap_or_default() }
pub fn duplicate_profile(src_id: &str, new_id: &str, new_name: &str) -> io::Result<Profile> {
    duplicate_profile_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, src_id, new_id, new_name)
}
pub fn rename_profile(id: &str, new_name: &str) -> io::Result<()> {
    rename_profile_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id, new_name)
}
pub fn delete_profile(id: &str) -> io::Result<Option<Profile>> {
    delete_profile_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id)
}
pub fn import_profile_safe(text: &str, requested_id: Option<&str>) -> io::Result<Profile> {
    import_profile_safe_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, text, requested_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::schema_widget::Anchor;

    #[test]
    fn b14_export_strips_personal_and_import_rejects_future_traversal() {
        let d = std::env::temp_dir().join(format!("winrust-luna-prof-b14-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut p = Profile { enabled: true, profile_id: "luna05".into(), widgets: presets::preset_widgets("luna05"), ..Profile::default() };
        p.widgets[0].asset_id = "secret.jpg".into();
        p.widgets[0].title = "My Note".into();
        let exported = export_profile_sanitized(&p);
        assert!(!exported.contains("secret.jpg") && !exported.contains("notes-main") && !exported.contains("My Note"));
        assert!(!exported.contains("prev.style"));

        let imported = import_profile_safe_in(&d, &exported, None).unwrap();
        assert_ne!(imported.profile_id, "luna05");
        assert!(is_safe_id(&imported.profile_id));
        assert!(import_profile_safe_in(&d, "schema_version=99\nenabled=1\nprofile_id=x\n", None).is_err());
        assert!(import_profile_safe_in(&d, "schema_version=2\nenabled=1\nprofile_id=../evil\n", None).is_err());
        let bad_asset = "schema_version=2\nenabled=1\nprofile_id=ok\nw.0.id=p1\nw.0.kind=photo\nw.0.anchor=left\nw.0.col=0\nw.0.row=0\nw.0.w=1\nw.0.h=1\nw.0.asset_id=..\\x.jpg\n";
        assert!(import_profile_safe_in(&d, bad_asset, None).is_err());
        // Check duplicate, rename (immutable id), delete protections, and active fallback.
        let dup = duplicate_profile_in(&d, "pulse", "my-pulse", "Work").unwrap();
        assert_eq!((dup.profile_id.as_str(), dup.widgets.len()), ("my-pulse", 3));
        assert_eq!(dup.widgets[0].anchor, Anchor::Left);
        rename_profile_in(&d, "my-pulse", "Studio").unwrap();
        let list = list_profiles_in(&d);
        assert!(list.iter().any(|m| m.id == "my-pulse" && m.name == "Studio"));
        assert!(delete_profile_in(&d, "luna05").is_err());
        assert!(delete_profile_in(&d, "aurora").is_err());
        assert!(delete_profile_in(&d, "pulse").is_err());
        switch_profile_in(&d, "my-pulse", None).unwrap();
        let fallback = delete_profile_in(&d, "my-pulse").unwrap().unwrap();
        assert_eq!(fallback.profile_id, "luna05");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn c12_hundred_rapid_profile_switches_without_corruption_or_drift() {
        let d = std::env::temp_dir().join(format!("winrust-luna-prof-c12-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ids = ["luna05", "aurora", "pulse"];
        for i in 0..100 {
            let id = ids[i % ids.len()];
            let p = switch_profile_in(&d, id, None).unwrap();
            assert_eq!(p.profile_id, id);
            assert_eq!(p.revision, (i + 1) as u64);
            let reloaded = load_in(&d);
            assert_eq!(reloaded, p);
            assert_eq!(reloaded.widgets.len(), presets::preset_widgets(id).len());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
