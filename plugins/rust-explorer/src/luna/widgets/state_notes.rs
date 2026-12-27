//! Notes checklist runtime state, debounced atomic persistence, and full CRUD helpers.
use std::{path::Path, time::{Duration, Instant}};
use winrust_common::luna::store::{NoteItem, load_notes, load_notes_in, save_notes, save_notes_in};

pub(crate) const NOTES_DEBOUNCE: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(crate) struct NoteState {
    pub items: Vec<NoteItem>,
    pub dirty_since: Option<Instant>,
    pub save_error: Option<String>,
    pub loaded: bool,
}

impl NoteState {
    pub(crate) fn load_with(&mut self, key: &str, dir: Option<&Path>) {
        if self.loaded { return; }
        let res = match dir {
            Some(d) => load_notes_in(d, key),
            None => load_notes(key),
        };
        match res {
            Ok(items) => { self.items = items; self.save_error = None; }
            Err(e) => { self.save_error = Some(e.to_string()); }
        }
        self.loaded = true;
    }

    pub(crate) fn add(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() { return false; }
        let next_id = self.items.iter().map(|i| i.id).max().unwrap_or(0).saturating_add(1);
        self.items.push(NoteItem { id: next_id, done: false, text: trimmed.to_string() });
        self.dirty_since = Some(Instant::now());
        true
    }

    pub(crate) fn toggle(&mut self, item_id: u64) -> bool {
        let Some(it) = self.items.iter_mut().find(|i| i.id == item_id) else { return false; };
        it.done = !it.done;
        self.dirty_since = Some(Instant::now());
        true
    }

    pub(crate) fn edit(&mut self, item_id: u64, new_text: &str) -> bool {
        let trimmed = new_text.trim();
        if trimmed.is_empty() { return false; }
        let Some(it) = self.items.iter_mut().find(|i| i.id == item_id) else { return false; };
        if it.text == trimmed { return false; }
        it.text = trimmed.to_string();
        self.dirty_since = Some(Instant::now());
        true
    }

    pub(crate) fn delete(&mut self, item_id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != item_id);
        if self.items.len() == before { return false; }
        self.dirty_since = Some(Instant::now());
        true
    }

    pub(crate) fn flush_with(&mut self, key: &str, force: bool, now: Instant, dir: Option<&Path>) -> bool {
        let due = force
            || self.dirty_since.is_some_and(|at| now.saturating_duration_since(at) >= NOTES_DEBOUNCE);
        if !due { return false; }
        let res = match dir {
            Some(d) => save_notes_in(d, key, &self.items),
            None => save_notes(key, &self.items),
        };
        match res {
            Ok(()) => {
                self.dirty_since = None;
                self.save_error.take().is_some()
            }
            Err(e) => {
                self.dirty_since = None;
                self.save_error = Some(e.to_string());
                true
            }
        }
    }

    pub(crate) fn flush(&mut self, key: &str, force: bool, now: Instant) -> bool {
        self.flush_with(key, force, now, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-notes-crud-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn notes_crud_and_persistence_round_trip() {
        let dir = temp_dir("main");
        let mut ns = NoteState::default();
        ns.load_with("notes-main", Some(&dir));
        assert!(ns.items.is_empty());

        assert!(!ns.add("   "));
        assert!(ns.add("Buy milk"));
        assert!(ns.add("Write tests"));
        assert_eq!(ns.items.len(), 2);
        let id1 = ns.items[0].id;
        let id2 = ns.items[1].id;

        // Toggle preserves row order (no row jumping).
        assert!(ns.toggle(id1));
        assert!(ns.items[0].done);
        assert_eq!(ns.items[0].id, id1);
        assert_eq!(ns.items[1].id, id2);

        // Edit trims text and ignores blank/no-op updates.
        assert!(!ns.edit(id1, "   "));
        assert!(!ns.edit(id1, "Buy milk"));
        assert!(ns.edit(id1, "  Buy oat milk  "));
        assert_eq!(ns.items[0].text, "Buy oat milk");

        // Flush before debounce without force is a no-op; forced flush persists immediately.
        let now = Instant::now();
        ns.flush_with("notes-main", false, now, Some(&dir));
        assert!(ns.dirty_since.is_some());
        ns.flush_with("notes-main", true, now, Some(&dir));
        assert!(ns.dirty_since.is_none());

        // Delete persists on reload.
        assert!(ns.delete(id2));
        assert!(!ns.delete(999));
        let after_del = ns.dirty_since.unwrap() + NOTES_DEBOUNCE;
        ns.flush_with("notes-main", false, after_del, Some(&dir));
        assert!(ns.dirty_since.is_none());

        let mut reloaded = NoteState::default();
        reloaded.load_with("notes-main", Some(&dir));
        assert_eq!(reloaded.items.len(), 1);
        assert_eq!(reloaded.items[0].text, "Buy oat milk");
        assert!(reloaded.items[0].done);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notes_sibling_isolation_keeps_lists_separate() {
        let dir = temp_dir("sib");
        let mut a = NoteState::default();
        let mut b = NoteState::default();
        a.load_with("notes-a", Some(&dir));
        b.load_with("notes-b", Some(&dir));

        assert!(a.add("Alpha task"));
        assert!(b.add("Beta task"));
        a.flush_with("notes-a", true, Instant::now(), Some(&dir));
        b.flush_with("notes-b", true, Instant::now(), Some(&dir));

        let mut a2 = NoteState::default();
        let mut b2 = NoteState::default();
        a2.load_with("notes-a", Some(&dir));
        b2.load_with("notes-b", Some(&dir));
        assert_eq!(a2.items.len(), 1);
        assert_eq!(a2.items[0].text, "Alpha task");
        assert_eq!(b2.items.len(), 1);
        assert_eq!(b2.items[0].text, "Beta task");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
