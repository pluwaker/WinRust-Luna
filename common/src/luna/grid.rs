//! Pure grid placement & transactional edit-mode engine with undo/redo.
use super::assets::is_safe_asset_id;
use super::schema::Profile;
use super::schema_widget::{Anchor, WidgetInstance, WidgetKind};
use super::stacks::{self, StackGroup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackSelect<'a> {
    Active(&'a str),
    Step(isize),
}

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
    undo_stack: Vec<(Vec<WidgetInstance>, Vec<StackGroup>)>,
    redo_stack: Vec<(Vec<WidgetInstance>, Vec<StackGroup>)>,
}

impl DraftEditor {
    pub fn enter(profile: &Profile) -> Self {
        Self { base: profile.clone(), draft: profile.clone(), undo_stack: Vec::new(), redo_stack: Vec::new() }
    }

    pub fn profile(&self) -> &Profile { &self.draft }

    pub fn is_dirty(&self) -> bool { self.draft.widgets != self.base.widgets || self.draft.stacks != self.base.stacks }

    fn push_undo(&mut self) {
        self.undo_stack.push((self.draft.widgets.clone(), self.draft.stacks.clone()));
        self.redo_stack.clear();
    }

    fn find_idx(&self, id: &str) -> Option<usize> { self.draft.widgets.iter().position(|w| w.id == id) }

    fn overlaps_any(&self, candidate: &WidgetInstance, ignore_a: usize, ignore_b: Option<usize>) -> bool {
        self.draft.widgets.iter().enumerate().any(|(i, other)| {
            i != ignore_a && Some(i) != ignore_b && other.visible && candidate.overlaps(other)
                && !stacks::same_stack(&self.draft.stacks, &candidate.id, &other.id)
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
            .filter(|&(i, w)| i != idx && w.visible && target.overlaps(w) && !stacks::same_stack(&self.draft.stacks, &target.id, &w.id))
            .map(|(i, _)| i)
            .collect();
        let moved_stack = stacks::stack_of(&self.draft.stacks, &old.id).cloned();
        match hits.as_slice() {
            [] => {
                self.push_undo();
                if let Some(st) = moved_stack {
                    stacks::move_stack_members(&mut self.draft.widgets, &st, anchor, col, row);
                } else {
                    self.draft.widgets[idx] = target;
                }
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
                if let Some(st) = moved_stack {
                    stacks::move_stack_members(&mut self.draft.widgets, &st, anchor, col, row);
                } else {
                    self.draft.widgets[idx] = target;
                }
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

    pub fn move_free(&mut self, id: &str, x_dip: i32, y_dip: i32) -> MoveOutcome {
        if !(-16384..=16384).contains(&x_dip) || !(-16384..=16384).contains(&y_dip) { return MoveOutcome::Blocked; }
        let Some(idx) = self.find_idx(id) else { return MoveOutcome::Blocked; };
        if self.draft.widgets[idx].pos_x_dip == Some(x_dip) && self.draft.widgets[idx].pos_y_dip == Some(y_dip) { return MoveOutcome::Moved; }
        self.push_undo();
        super::grid_ops::apply_move_free(&mut self.draft.widgets, &self.draft.stacks, id, x_dip, y_dip);
        MoveOutcome::Moved
    }

    pub fn nudge_free(&mut self, id: &str, dx_dip: i32, dy_dip: i32, mon_w_dip: i32, mon_h_dip: i32) -> MoveOutcome {
        let Some(idx) = self.find_idx(id) else { return MoveOutcome::Blocked; };
        let (nx, ny) = super::grid_ops::clamp_nudge_free(&self.draft.widgets[idx], dx_dip, dy_dip, mon_w_dip, mon_h_dip);
        self.move_free(id, nx, ny)
    }

    pub fn resize(&mut self, id: &str, w: u8, h: u8) -> Result<(), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        let (nc, nr) = super::grid_ops::resize_candidate(&self.draft.widgets, idx, w, h)?;
        self.push_undo();
        let item = &mut self.draft.widgets[idx];
        item.col = nc;
        item.row = nr;
        item.w = w;
        item.h = h;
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
        super::grid_ops::find_first_slot(&self.draft.widgets, anchor, w, h)
    }

    /// Restores a hidden widget at its saved slot if free, else places it at the nearest free slot without
    /// displacing any neighbor (A10).
    pub fn restore_or_place(&mut self, id: &str) -> Result<(Anchor, u8, u8), PlaceError> {
        let idx = self.find_idx(id).ok_or(PlaceError::NotFound)?;
        let cur = self.draft.widgets[idx].clone();
        if cur.visible { return Ok((cur.anchor, cur.col, cur.row)); }
        let mut probe = cur.clone();
        probe.visible = true;
        if probe.fits_grid() && !self.overlaps_any(&probe, idx, None) {
            self.push_undo();
            self.draft.widgets[idx].visible = true;
            return Ok((cur.anchor, cur.col, cur.row));
        }
        let alt = if cur.anchor == Anchor::Left { Anchor::Right } else { Anchor::Left };
        let (anchor, col, row) = self.first_slot(cur.anchor, cur.w, cur.h).map(|(c, r)| (cur.anchor, c, r))
            .or_else(|| self.first_slot(alt, cur.w, cur.h).map(|(c, r)| (alt, c, r)))
            .ok_or(PlaceError::NoSpace)?;
        self.push_undo();
        let w = &mut self.draft.widgets[idx];
        w.anchor = anchor;
        w.col = col;
        w.row = row;
        w.visible = true;
        Ok((anchor, col, row))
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
        if let Some(s_idx) = self.draft.stacks.iter().position(|s| s.ordered_ids.iter().any(|m| m == id)) {
            stacks::detach_from_stack(&mut self.draft.stacks, s_idx, id);
        }
        true
    }

    pub fn stack_widgets(&mut self, drag_id: &str, target_id: &str) -> Result<String, PlaceError> {
        let mut probe = self.draft.clone(); let id = stacks::stack_widgets(&mut probe, drag_id, target_id)?;
        self.push_undo(); self.draft = probe; Ok(id)
    }

    pub fn stack_select(&mut self, stack_id: &str, sel: StackSelect<'_>) -> Result<String, PlaceError> {
        let mut probe = self.draft.clone(); let active = stacks::stack_select(&mut probe, stack_id, sel)?;
        self.push_undo(); self.draft = probe; Ok(active)
    }

    pub fn stack_reorder(&mut self, stack_id: &str, member_id: &str, delta: isize) -> Result<(), PlaceError> {
        let mut probe = self.draft.clone(); stacks::stack_reorder(&mut probe, stack_id, member_id, delta)?;
        self.push_undo(); self.draft = probe; Ok(())
    }

    pub fn stack_extract(&mut self, member_id: &str, target_slot: Option<(Anchor, u8, u8)>) -> Result<(Anchor, u8, u8), PlaceError> {
        let mut probe = self.draft.clone(); let slot = stacks::stack_extract(&mut probe, member_id, target_slot)?;
        self.push_undo(); self.draft = probe; Ok(slot)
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
        let Some((w, s)) = self.undo_stack.pop() else { return false; };
        self.redo_stack.push((self.draft.widgets.clone(), self.draft.stacks.clone()));
        self.draft.widgets = w; self.draft.stacks = s; true
    }

    pub fn redo(&mut self) -> bool {
        let Some((w, s)) = self.redo_stack.pop() else { return false; };
        self.undo_stack.push((self.draft.widgets.clone(), self.draft.stacks.clone()));
        self.draft.widgets = w; self.draft.stacks = s; true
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
        assert_eq!(full.resize("crown", 2, 2), Err(PlaceError::Collision));
        assert_eq!(full.resize("wings", 2, 1), Err(PlaceError::Collision));
    }

    #[test]
    fn a05_a07_a10_hide_move_smart_edge_resize_and_restore_without_displacing() {
        let mut ed = DraftEditor::enter(&luna_profile());
        // A05: hide timer at (2,4), move resources from (2,3) -> (2,4); (2,3) freed.
        ed.set_visible("timer", false).unwrap();
        assert_eq!(ed.move_or_swap("resources", Anchor::Left, 2, 4), MoveOutcome::Moved);
        let res = ed.profile().widgets.iter().find(|w| w.id == "resources").unwrap();
        assert_eq!((res.col, res.row), (2, 4));
        // A10: restore hidden timer -> lands at (2,3) without displacing resources at (2,4).
        assert_eq!(ed.restore_or_place("timer"), Ok((Anchor::Left, 2, 3)));
        let res = ed.profile().widgets.iter().find(|w| w.id == "resources").unwrap();
        assert_eq!((res.col, res.row), (2, 4));

        // A07: timer at (2,4) vs notes 2x2 -> Collision; shrink notes to 2x1 at (0,3) -> timer resizes to 2x1 at (1,4).
        let mut ed2 = DraftEditor::enter(&luna_profile());
        assert_eq!(ed2.resize("timer", 2, 1), Err(PlaceError::Collision));
        assert_eq!(ed2.resize("notes", 2, 1), Ok(()));
        assert_eq!(ed2.resize("timer", 2, 1), Ok(()));
        let timer = ed2.profile().widgets.iter().find(|w| w.id == "timer").unwrap();
        assert_eq!((timer.col, timer.row, timer.w, timer.h), (1, 4, 2, 1));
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

    #[test]
    fn b12_stack_merge_select_reorder_extract_dissolve_max8_and_no_nesting() {
        let mut p = Profile { enabled: true, widgets: Vec::new(), ..Profile::default() };
        for i in 0..9 {
            p.widgets.push(WidgetInstance::new(&format!("p{i}"), WidgetKind::Photo, Anchor::Left, (i % 3) as u8, (i / 3) as u8, 1, 1));
        }
        p.widgets.push(WidgetInstance::new("other", WidgetKind::Photo, Anchor::Right, 0, 0, 1, 1));
        let mut ed = DraftEditor::enter(&p);
        let sid = ed.stack_widgets("p1", "p0").unwrap();
        assert_eq!(ed.profile().stacks.len(), 1);
        assert_eq!(ed.profile().stacks[0].active_id, "p1");
        // Overlapping members of same stack pass validation.
        assert!(stacks::validate_stacks(&ed.profile().stacks, &ed.profile().widgets).is_ok());
        assert!(stacks::validate_no_overlap_with_stacks(&ed.profile().widgets, &ed.profile().stacks).is_ok());
        // Select by step and by explicit id.
        assert_eq!(ed.stack_select(&sid, StackSelect::Step(1)).unwrap(), "p0");
        assert_eq!(ed.stack_select(&sid, StackSelect::Active("p1")).unwrap(), "p1");
        // Reorder member.
        ed.stack_reorder(&sid, "p1", -1).unwrap();
        assert_eq!(ed.profile().stacks[0].ordered_ids, vec!["p1", "p0"]);
        // Round-trip stack serialization.
        let txt = crate::luna::format_profile(ed.profile());
        assert!(txt.contains("st.0.id=") && txt.contains("st.0.members=p1,p0"));
        assert_eq!(crate::luna::parse_profile(&txt).unwrap(), *ed.profile());
        // Extract auto-dissolves stack when <= 1 remains.
        let slot = ed.stack_extract("p1", Some((Anchor::Right, 1, 0))).unwrap();
        assert_eq!(slot, (Anchor::Right, 1, 0));
        assert!(ed.profile().stacks.is_empty());
        // Fill up to max 8 members; 9th rejected.
        let sid2 = ed.stack_widgets("p1", "p0").unwrap();
        for i in 2..8 { ed.stack_widgets(&format!("p{i}"), "p0").unwrap(); }
        assert_eq!(ed.profile().stacks[0].ordered_ids.len(), 8);
        assert_eq!(ed.stack_widgets("p8", "p0"), Err(PlaceError::Collision));
        // Reject nesting stack into another widget.
        assert_eq!(ed.stack_widgets("p0", "other"), Err(PlaceError::Collision));
        assert_eq!(ed.stack_select(&sid2, StackSelect::Step(0)).unwrap(), ed.profile().stacks[0].active_id);
    }
}
