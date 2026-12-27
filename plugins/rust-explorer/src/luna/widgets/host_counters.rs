//! Per-widget lifecycle counters and dirty predicate ensuring sibling isolation (A08).
use std::{cell::RefCell, collections::HashMap};
use winrust_common::luna::{WidgetInstance, grid::EditOverlay};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WidgetCounts {
    pub created: u64,
    pub destroyed: u64,
    pub painted: u64,
    pub photo_decodes: u64,
}

#[derive(Default)]
pub(crate) struct WidgetCounters {
    by_id: HashMap<String, WidgetCounts>,
}

impl WidgetCounters {
    pub(crate) fn record_created(&mut self, id: &str) { self.by_id.entry(id.into()).or_default().created += 1; }
    pub(crate) fn record_destroyed(&mut self, id: &str) { self.by_id.entry(id.into()).or_default().destroyed += 1; }
    pub(crate) fn record_painted(&mut self, id: &str) { self.by_id.entry(id.into()).or_default().painted += 1; }
    pub(crate) fn record_photo_decode(&mut self, id: &str) { self.by_id.entry(id.into()).or_default().photo_decodes += 1; }
    #[allow(dead_code)]
    pub(crate) fn get(&self, id: &str) -> WidgetCounts { self.by_id.get(id).copied().unwrap_or_default() }
    #[allow(dead_code)]
    pub(crate) fn clear(&mut self) { self.by_id.clear(); }
}

thread_local! { static COUNTERS: RefCell<WidgetCounters> = RefCell::new(WidgetCounters::default()); }

pub(crate) fn record_created(id: &str) { COUNTERS.with_borrow_mut(|c| c.record_created(id)); }
pub(crate) fn record_destroyed(id: &str) { COUNTERS.with_borrow_mut(|c| c.record_destroyed(id)); }
pub(crate) fn record_painted(id: &str) { COUNTERS.with_borrow_mut(|c| c.record_painted(id)); }
pub(crate) fn record_photo_decode(id: &str) { COUNTERS.with_borrow_mut(|c| c.record_photo_decode(id)); }
#[allow(dead_code)]
pub(crate) fn snapshot(id: &str) -> WidgetCounts { COUNTERS.with_borrow(|c| c.get(id)) }

/// Returns `(needs_repaint, needs_pos_update)` for a single widget during `host::sync` (A08).
/// Never marks unaffected sibling widgets dirty when selecting/resizing another widget.
#[allow(clippy::too_many_arguments)]
pub(crate) fn widget_is_dirty(
    prev_inst: &WidgetInstance,
    next_inst: &WidgetInstance,
    prev_rect: [i32; 4],
    next_rect: [i32; 4],
    prev_dpi: u32,
    next_dpi: u32,
    prev_edit: Option<&EditOverlay>,
    next_edit: Option<&EditOverlay>,
) -> (bool, bool) {
    let inst_changed = prev_inst != next_inst;
    let rect_changed = prev_rect != next_rect;
    let dpi_changed = prev_dpi != next_dpi;
    let edit_mode_toggled = prev_edit.is_some() != next_edit.is_some();
    let id = next_inst.id.as_str();
    let prev_sel = prev_edit.is_some_and(|e| e.selected_id.as_deref() == Some(id));
    let next_sel = next_edit.is_some_and(|e| e.selected_id.as_deref() == Some(id));
    let prev_forb = prev_sel && prev_edit.is_some_and(|e| e.forbidden);
    let next_forb = next_sel && next_edit.is_some_and(|e| e.forbidden);
    let selection_changed_for_this_id = prev_sel != next_sel || prev_forb != next_forb;
    let needs_repaint = inst_changed || rect_changed || dpi_changed || selection_changed_for_this_id || edit_mode_toggled;
    let needs_pos = rect_changed || dpi_changed;
    (needs_repaint, needs_pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::data::photo_cache::{CachedPhoto, PhotoKey, PhotoStatus, invalidate_entries};
    use std::sync::Arc;
    use winrust_common::luna::{Anchor, WidgetKind};

    fn dummy_pic(tag: u8) -> CachedPhoto {
        CachedPhoto { w: 1, h: 1, bgra: Arc::new(vec![tag, tag, tag, 255]) }
    }

    fn sync_step(
        counters: &mut WidgetCounters,
        prev: &[WidgetInstance],
        next: &[WidgetInstance],
        prev_edit: Option<&EditOverlay>,
        next_edit: Option<&EditOverlay>,
    ) {
        let mon = [0, 0, 1920, 1080];
        for nw in next {
            let pw = prev.iter().find(|p| p.id == nw.id).unwrap();
            let pr = winrust_common::luna::layout::widget_rect_px(mon, 96, pw);
            let nr = winrust_common::luna::layout::widget_rect_px(mon, 96, nw);
            let (repaint, _) = widget_is_dirty(pw, nw, pr, nr, 96, 96, prev_edit, next_edit);
            if repaint {
                counters.record_painted(&nw.id);
                if nw.kind == WidgetKind::Photo && pw.asset_id != nw.asset_id {
                    counters.record_photo_decode(&nw.id);
                }
            }
        }
    }

    #[test]
    fn a08_photo_replace_and_notes_resize_never_touch_siblings() {
        let mut angel = WidgetInstance::new("angel", WidgetKind::Photo, Anchor::Left, 0, 0, 2, 2);
        angel.asset_id = "angel1.jpg".into();
        let mut wings = WidgetInstance::new("wings", WidgetKind::Photo, Anchor::Left, 2, 1, 1, 1);
        wings.asset_id = "wings1.jpg".into();
        let notes = WidgetInstance::new("notes", WidgetKind::Notes, Anchor::Left, 0, 3, 2, 2);
        let base = vec![angel.clone(), wings.clone(), notes.clone()];
        let mut counters = WidgetCounters::default();

        // 1. Select & resize notes while already in edit mode.
        let edit_a = EditOverlay { selected_id: None, ..EditOverlay::default() };
        let edit_b = EditOverlay { selected_id: Some("notes".into()), ..EditOverlay::default() };
        let mut notes_small = notes.clone();
        notes_small.h = 1;
        sync_step(&mut counters, &base, &[angel.clone(), wings.clone(), notes_small], Some(&edit_a), Some(&edit_b));
        assert_eq!(counters.get("notes").painted, 1);
        assert_eq!(counters.get("angel"), WidgetCounts::default());
        assert_eq!(counters.get("wings"), WidgetCounts::default());

        // 2. Replace angel photo; sibling wings cache stays Ready, angel keeps old bitmap as Reloading.
        let mut cache = HashMap::new();
        let ka = PhotoKey { asset_id: "angel1.jpg".into(), w: 100, h: 100, crop_x: 50, crop_y: 50, zoom: 100 };
        let kw = PhotoKey { asset_id: "wings1.jpg".into(), w: 50, h: 50, crop_x: 50, crop_y: 50, zoom: 100 };
        cache.insert(ka.clone(), PhotoStatus::Ready(dummy_pic(1)));
        cache.insert(kw.clone(), PhotoStatus::Ready(dummy_pic(2)));
        let stale = invalidate_entries(&mut cache, Some("angel1.jpg"));
        assert_eq!(stale, vec![ka.clone()]);
        assert!(matches!(cache.get(&ka), Some(PhotoStatus::Reloading(_))));
        assert!(matches!(cache.get(&kw), Some(PhotoStatus::Ready(_))));

        let mut angel2 = angel.clone();
        angel2.asset_id = "angel2.jpg".into();
        sync_step(&mut counters, &base, &[angel2, wings, notes], Some(&edit_b), Some(&edit_b));
        assert_eq!(counters.get("angel"), WidgetCounts { created: 0, destroyed: 0, painted: 1, photo_decodes: 1 });
        assert_eq!(counters.get("wings"), WidgetCounts::default());
    }
}
