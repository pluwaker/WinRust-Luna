//! Pure grid placement & transactional edit-mode engine with undo/redo.
use super::assets::is_safe_asset_id;
use super::schema::Profile;
use super::schema_widget::{Anchor, GRID_ROWS, WidgetInstance, WidgetKind};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditOverlay {
    pub selected_id: Option<String>,
    pub drag_preview: Option<(Anchor, u8, u8, u8, u8)>,
    pub forbidden: bool,
    pub active_page: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    Moved,
    Swapped(String),
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceError {
    NotFound,
    InvalidSize,
    NoSpace,
    OutOfBounds,
    Collision,
}

/// Transactional draft editor over a `Profile` with snapshot undo/redo stacks.
pub struct DraftEditor {
    base: Profile,
    draft: Profile,
    undo_stack: Vec<Vec<WidgetInstance>>,
    redo_stack: Vec<Vec<WidgetInstance>>,
}

impl DraftEditor {
    pub fn enter(profile: &Profile) -> Self {
        Self { base: profile.clone(), draft: profile.clone(), undo_stack: Vec::new(), redo_stack: Vec::new() }
    }

    pub fn profile(&self) -> &Profile { &self.draft }

    pub fn is_dirty(&self) -> bool { self.draft.widgets != self.base.widgets }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.draft.widgets.clone());
        self.redo_stack.clear();
    }

    fn find_idx(&self, id: &str) -> Option<usize> {
        self.draft.widgets.iter().position(|w| w.id == id)
    }

    fn overlaps_any(&self, candidate: &WidgetInstance, ignore_a: usize, ignore_b: Option<usize>) -> bool {
        self.draft.widgets.iter().enumerate().any(|(i, other)| {
            i != ignore_a && Some(i) != ignore_b && other.visible && candidate.overlaps(other)
        })
    }

    pub fn move_or_swap(&mut self, id: &str, anchor: Anchor, col: u8, row: u8) -> MoveOutcome {
        let Some(idx) = self.find_idx(id) else { return MoveOutcome::Blocked; };
        let old = self.draft.widgets[idx].clone();
        let mut target = old.clone();
        target.anchor = anchor;
        target.col = col;
        target.row = row;
        if !target.fits_grid() { return MoveOutcome::Blocked; }
        if old.anchor == anchor && old.col == col && old.row == row { return MoveOutcome::Moved; }
        if !target.visible {
            self.push_undo();
            self.draft.widgets[idx] = target;
            return MoveOutcome::Moved;
        }
        let hits: Vec<usize> = self.draft.widgets.iter().enumerate()
            .filter(|&(i, w)| i != idx && w.visible && target.overlaps(w))
            .map(|(i, _)| i)
            .collect();
        match hits.as_slice() {
            [] => {
                self.push_undo();
                self.draft.widgets[idx] = target;
                MoveOutcome::Moved
            }
            &[other_idx] => {
                let mut moved_other = self.draft.widgets[other_idx].clone();
                moved_other.anchor = old.anchor;
                moved_other.col = old.col;
                moved_other.row = old.row;
                if !moved_other.fits_grid()
                    || target.overlaps(&moved_other)
                    || self.overlaps_any(&moved_other, idx, Some(other_idx))
                    || self.overlaps_any(&target, idx, Some(other_idx))
                {
                    return MoveOutcome::Blocked;
                }
                let swapped_id = moved_other.id.clone();
                self.push_undo();
                self.draft.widgets[idx] = target;
                self.draft.widgets[other_idx] = moved_other;
                MoveOutcome::Swapped(swapped_id)
            }
            _ => MoveOutcome::Blocked,
        }
    }

    pub fn nudge(&mut self, id: &str, dc: i8, dr: i8) -> MoveOutcome {
        let Some(idx) = self.find_idx(id) else { return MoveOutcome::Blocked; };
        let w = &self.draft.widgets[idx];
        let nc = w.col as i16 + dc as i16;
        let nr = w.row as i16 + dr as i16;
        if nc < 0 || nr < 0 || nc > u8::MAX as i16 || nr > u8::MAX as i16 { return MoveOutcome::Blocked; }
        self.move_or_swap(id, w.anchor, nc as u8, nr as u8)
    }

    pub fn resize(&mut self, id: &str, w: u8, h: u8) -> Result<(), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        let mut next = self.draft.widgets[idx].clone();
        if !next.kind.allowed_sizes().contains(&(w, h)) { return Err(PlaceError::InvalidSize); }
        next.w = w;
        next.h = h;
        if !next.fits_grid() { return Err(PlaceError::OutOfBounds); }
        if next.visible && self.overlaps_any(&next, idx, None) { return Err(PlaceError::Collision); }
        self.push_undo();
        self.draft.widgets[idx] = next;
        Ok(())
    }

    pub fn cycle_size(&mut self, id: &str, dir: i8) -> Result<(u8, u8), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        let sizes = self.draft.widgets[idx].kind.allowed_sizes();
        let cur = (self.draft.widgets[idx].w, self.draft.widgets[idx].h);
        let pos = sizes.iter().position(|&s| s == cur).unwrap_or(0) as isize;
        let step = if dir < 0 { -1 } else { 1 };
        let next_pos = (pos + step).rem_euclid(sizes.len() as isize) as usize;
        let (nw, nh) = sizes[next_pos];
        self.resize(id, nw, nh)?;
        Ok((nw, nh))
    }

    /// Toggles visibility while preserving `asset_id`, `crop_*`, `content_id`, and size (B04).
    pub fn set_visible(&mut self, id: &str, visible: bool) -> Result<(), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        if self.draft.widgets[idx].visible == visible { return Ok(()); }
        if visible {
            let mut probe = self.draft.widgets[idx].clone();
            probe.visible = true;
            if self.overlaps_any(&probe, idx, None) { return Err(PlaceError::Collision); }
        }
        self.push_undo();
        self.draft.widgets[idx].visible = visible;
        Ok(())
    }

    fn first_slot(&self, anchor: Anchor, w: u8, h: u8) -> Option<(u8, u8)> {
        let max_c = anchor.max_cols();
        if w > max_c || h > GRID_ROWS { return None; }
        for row in 0..=(GRID_ROWS - h) {
            for col in 0..=(max_c - w) {
                let probe = WidgetInstance::new("_", WidgetKind::Photo, anchor, col, row, w, h);
                let free = self.draft.widgets.iter().all(|o| !o.visible || !probe.overlaps(o));
                if free { return Some((col, row)); }
            }
        }
        None
    }

    pub fn add_widget(&mut self, kind: WidgetKind, w: u8, h: u8, prefer_anchor: Anchor) -> Result<String, PlaceError> {
        if !kind.allowed_sizes().contains(&(w, h)) { return Err(PlaceError::InvalidSize); }
        let alt = if prefer_anchor == Anchor::Left { Anchor::Right } else { Anchor::Left };
        let (anchor, col, row) = self.first_slot(prefer_anchor, w, h).map(|(c, r)| (prefer_anchor, c, r))
            .or_else(|| self.first_slot(alt, w, h).map(|(c, r)| (alt, c, r)))
            .ok_or(PlaceError::NoSpace)?;
        let mut n = 1usize;
        let id = loop {
            let cand = format!("{}-{n}", kind.as_str());
            if self.find_idx(&cand).is_none() { break cand; }
            n += 1;
        };
        let mut inst = WidgetInstance::new(&id, kind, anchor, col, row, w, h);
        if matches!(kind, WidgetKind::Notes | WidgetKind::Timer) { inst.content_id = id.clone(); }
        self.push_undo();
        self.draft.widgets.push(inst);
        Ok(id)
    }

    pub fn remove_widget(&mut self, id: &str) -> bool {
        let Some(idx) = self.find_idx(id) else { return false; };
        self.push_undo();
        self.draft.widgets.remove(idx);
        true
    }

    pub fn set_photo(&mut self, id: &str, asset_id: &str, crop_x: u8, crop_y: u8, zoom: u16) -> Result<(), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        if !asset_id.is_empty() && !is_safe_asset_id(asset_id) { return Err(PlaceError::InvalidSize); }
        self.push_undo();
        let w = &mut self.draft.widgets[idx];
        w.asset_id = asset_id.to_string();
        w.crop_x = crop_x.min(100);
        w.crop_y = crop_y.min(100);
        w.zoom = zoom.clamp(100, 300);
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else { return false; };
        self.redo_stack.push(self.draft.widgets.clone());
        self.draft.widgets = prev;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else { return false; };
        self.undo_stack.push(self.draft.widgets.clone());
        self.draft.widgets = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::presets::preset_widgets;

    fn luna_profile() -> Profile {
        Profile { enabled: true, widgets: preset_widgets("luna05"), ..Profile::default() }
    }

    #[test]
    fn b01_add_undo_leaves_11_widgets_and_b03_full_grid_returns_no_space() {
        let mut ed = DraftEditor::enter(&Profile { enabled: true, widgets: preset_widgets("aurora"), ..Profile::default() });
        let id = ed.add_widget(WidgetKind::NowPlaying, 2, 1, Anchor::Left).unwrap();
        assert_eq!(ed.profile().widgets.len(), 6);
        assert!(ed.undo() && !ed.is_dirty());
        assert_eq!(ed.profile().widgets.len(), 5);
        assert!(ed.redo() && ed.remove_widget(&id));

        let mut full = DraftEditor::enter(&luna_profile());
        assert_eq!(full.add_widget(WidgetKind::Month, 1, 1, Anchor::Left), Err(PlaceError::InvalidSize));
        assert_eq!(full.add_widget(WidgetKind::Photo, 1, 1, Anchor::Left), Err(PlaceError::NoSpace));
        assert_eq!(full.resize("crown", 2, 2), Err(PlaceError::OutOfBounds));
        assert_eq!(full.resize("wings", 2, 1), Err(PlaceError::OutOfBounds));
    }

    #[test]
    fn b02_swap_and_nudge_never_lose_neighbor() {
        let mut ed = DraftEditor::enter(&luna_profile());
        assert_eq!(ed.move_or_swap("crown", Anchor::Left, 2, 1), MoveOutcome::Swapped("wings".into()));
        assert_eq!(ed.profile().widgets.iter().find(|w| w.id == "crown").unwrap().row, 1);
        assert_eq!(ed.profile().widgets.iter().find(|w| w.id == "wings").unwrap().row, 0);
        assert_eq!(ed.nudge("wings", 1, 0), MoveOutcome::Blocked);
        assert!(ed.undo());
        assert_eq!(ed.profile().widgets.iter().find(|w| w.id == "crown").unwrap().row, 0);
    }

    #[test]
    fn b04_hide_and_restore_preserves_photo_asset_and_crop() {
        let mut ed = DraftEditor::enter(&luna_profile());
        ed.set_photo("angel", "abc123.jpg", 20, 80, 175).unwrap();
        ed.set_visible("angel", false).unwrap();
        ed.set_visible("angel", true).unwrap();
        let a = ed.profile().widgets.iter().find(|w| w.id == "angel").unwrap();
        assert_eq!((a.asset_id.as_str(), a.crop_x, a.crop_y, a.zoom, a.w, a.h), ("abc123.jpg", 20, 80, 175, 2, 2));
        assert_eq!(ed.set_photo("angel", "../bad.jpg", 50, 50, 100), Err(PlaceError::InvalidSize));
    }
}
