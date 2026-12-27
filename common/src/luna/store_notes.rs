//! Per-widget notes checklist persistence (`%APPDATA%\WinRust\luna\notes\<safe_id>.txt`).
use std::{io, path::{Path, PathBuf}};

use crate::style::write_atomic_bytes;
use super::schema_widget::{escape_val, is_safe_id, unescape_val};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteItem {
    pub id: u64,
    pub done: bool,
    pub text: String,
}

fn notes_path(d: &Path, content_id: &str) -> io::Result<PathBuf> {
    if !is_safe_id(content_id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe notes content_id"));
    }
    Ok(d.join("notes").join(format!("{content_id}.txt")))
}

pub fn load_notes_in(d: &Path, content_id: &str) -> io::Result<Vec<NoteItem>> {
    let path = notes_path(d, content_id)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut items = Vec::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(&text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut parts = line.splitn(3, '\t');
        let (Some(id_s), Some(done_s), Some(txt)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(id) = id_s.parse::<u64>() else { continue };
        let done = done_s == "1" || done_s == "true";
        items.push(NoteItem { id, done, text: unescape_val(txt) });
    }
    Ok(items)
}

pub fn save_notes_in(d: &Path, content_id: &str, items: &[NoteItem]) -> io::Result<()> {
    let path = notes_path(d, content_id)?;
    let mut out = String::new();
    for it in items {
        out.push_str(&format!("{}\t{}\t{}\n", it.id, u8::from(it.done), escape_val(&it.text)));
    }
    write_atomic_bytes(&path, out.as_bytes())
}

pub fn load_notes(content_id: &str) -> io::Result<Vec<NoteItem>> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    load_notes_in(&d, content_id)
}

pub fn save_notes(content_id: &str, items: &[NoteItem]) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_notes_in(&d, content_id, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_round_trip_and_reject_traversal() {
        let d = std::env::temp_dir().join(format!("winrust-luna-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let items = vec![
            NoteItem { id: 1, done: false, text: "Buy milk\nnow=1".into() },
            NoteItem { id: 2, done: true, text: "Done\\ok".into() },
        ];
        save_notes_in(&d, "notes-main", &items).unwrap();
        assert_eq!(load_notes_in(&d, "notes-main").unwrap(), items);
        assert!(save_notes_in(&d, "../escape", &items).is_err());
        assert!(load_notes_in(&d, "a/b").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
