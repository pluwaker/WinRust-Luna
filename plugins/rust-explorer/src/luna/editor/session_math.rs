//! Pure grid hit-test, drag threshold, layered Esc resolution, and error copy for Luna edit mode.
use winrust_common::{
    luna::{Anchor, GRID_ROWS, MAX_STACK_MEMBERS, Profile, WidgetInstance, grid::{DraftEditor, MoveOutcome, PlaceError}, layout, stacks},
    t,
};
use windows_sys::Win32::Foundation::RECT;

pub(super) const STACK_HOLD_MS: u64 = 450;

pub(super) fn is_stack_center_hit(r: RECT, sx: i32, sy: i32) -> bool {
    let w = (r.right - r.left).max(1);
    let h = (r.bottom - r.top).max(1);
    let mx = w / 5; // 20% inset on each edge -> central 60%
    let my = h / 5;
    sx >= r.left + mx && sx <= r.right - mx && sy >= r.top + my && sy <= r.bottom - my
}

pub(super) fn find_stack_target(
    profile: &Profile,
    drag_id: &str,
    drag_w: u8,
    drag_h: u8,
    mon: [i32; 4],
    dpi: u32,
    sx: i32,
    sy: i32,
) -> Option<(String, RECT)> {
    // Reject stacking if the dragged widget is already inside a stack (no nesting).
    if stacks::stack_of(&profile.stacks, drag_id).is_some() { return None; }
    let drag_inst = profile.widgets.iter().find(|w| w.id == drag_id)?;
    for w in &profile.widgets {
        if w.id == drag_id || !w.visible || w.w != drag_w || w.h != drag_h { continue; }
        if !stacks::is_widget_active_in_stack(&profile.stacks, &w.id) { continue; }
        if !drag_inst.kind.allowed_sizes().contains(&(w.w, w.h)) { continue; }
        if stacks::stack_of(&profile.stacks, &w.id).is_some_and(|s| s.ordered_ids.len() >= MAX_STACK_MEMBERS) {
            continue;
        }
        let r = slot_rect(mon, dpi, w, w.anchor, w.col, w.row);
        if is_stack_center_hit(r, sx, sy) {
            return Some((w.id.clone(), r));
        }
    }
    None
}

pub(super) fn slot_rect(mon: [i32; 4], dpi: u32, w: &WidgetInstance, anchor: Anchor, col: u8, row: u8) -> RECT {
    let mut probe = w.clone();
    probe.anchor = anchor; probe.col = col; probe.row = row;
    let r = layout::widget_rect_px(mon, dpi, &probe);
    RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] }
}

pub(super) fn can_place_at(profile: &Profile, id: &str, anchor: Anchor, col: u8, row: u8) -> bool {
    let mut probe = DraftEditor::enter(profile);
    probe.move_or_swap(id, anchor, col, row) != MoveOutcome::Blocked
}

pub(super) fn place_slots(profile: &Profile, w: &WidgetInstance, mon: [i32; 4], dpi: u32) -> Vec<super::drag_guide::PlaceSlot> {
    let mut out = Vec::new();
    for anchor in [Anchor::Left, Anchor::Right] {
        let max_c = anchor.max_cols();
        if w.w > max_c || w.h > GRID_ROWS { continue; }
        for row in 0..=(GRID_ROWS - w.h) {
            for col in 0..=(max_c - w.w) {
                if anchor == w.anchor && col == w.col && row == w.row { continue; }
                let valid = can_place_at(profile, &w.id, anchor, col, row);
                out.push(super::drag_guide::PlaceSlot { anchor, col, row, rect: slot_rect(mon, dpi, w, anchor, col, row), valid });
            }
        }
    }
    out
}

pub(super) fn drag_guide_data(prof: &Profile, id: &str, mon: [i32; 4], dpi: u32, sx: i32, sy: i32, w: u8, h: u8) -> Option<(winrust_common::luna::grid::EditOverlay, windows_sys::Win32::Foundation::RECT, Option<(windows_sys::Win32::Foundation::RECT, bool)>)> {
    let inst = prof.widgets.iter().find(|x| x.id == id)?;
    let origin = slot_rect(mon, dpi, inst, inst.anchor, inst.col, inst.row);
    let slot = hit_grid_slot(mon, dpi, sx, sy, w, h);
    let preview = slot.map(|(a, c, r)| (slot_rect(mon, dpi, inst, a, c, r), can_place_at(prof, id, a, c, r)));
    let ov = winrust_common::luna::grid::EditOverlay {
        selected_id: Some(id.to_string()),
        drag_preview: slot.map(|(a, c, r)| (a, c, r, w, h)),
        forbidden: preview.is_none_or(|(_, ok)| !ok),
        active_page: 0,
    };
    Some((ov, origin, preview))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EscAction {
    CancelDrag,
    ClosePopover,
    CloseGallery,
    ConfirmDiscard,
    ExitDiscard,
}

pub(crate) fn resolve_esc(dragging: bool, popover_open: bool, gallery_open: bool, dirty: bool) -> EscAction {
    if dragging { EscAction::CancelDrag }
    else if popover_open { EscAction::ClosePopover }
    else if gallery_open { EscAction::CloseGallery }
    else if dirty { EscAction::ConfirmDiscard }
    else { EscAction::ExitDiscard }
}

pub(crate) fn exceeds_drag_threshold(dx: i32, dy: i32, sys_x: i32, sys_y: i32, min_5dip_px: i32) -> bool {
    let tx = sys_x.max(min_5dip_px).max(1);
    let ty = sys_y.max(min_5dip_px).max(1);
    dx.abs() >= tx || dy.abs() >= ty
}

pub(crate) fn hit_grid_slot(mon: [i32; 4], dpi: u32, sx: i32, sy: i32, w: u8, h: u8) -> Option<(Anchor, u8, u8)> {
    let d = if dpi == 0 { 96 } else { dpi } as i64;
    let mw_dip = (((mon[2] - mon[0]).max(0) as i64 * 96 + d / 2) / d) as i32;
    let mh_dip = (((mon[3] - mon[1]).max(0) as i64 * 96 + d / 2) / d) as i32;
    let px_dip = (((sx - mon[0]) as i64 * 96) / d) as i32;
    let py_dip = (((sy - mon[1]) as i64 * 96) / d) as i32;
    let g = layout::grid_spec(mw_dip, mh_dip);
    let step = (g.cell + g.gap).max(1);
    let row = ((py_dip - g.top + g.gap / 2).div_euclid(step)).clamp(0, (GRID_ROWS.saturating_sub(h)) as i32) as u8;
    let left_end = g.edge + 3 * g.cell + 2 * g.gap;
    let right_w = 2 * g.cell + g.gap;
    let right_start = mw_dip - g.edge - right_w;
    if px_dip < (left_end + right_start) / 2 {
        let col = ((px_dip - g.edge + g.gap / 2).div_euclid(step)).clamp(0, (3u8.saturating_sub(w)) as i32) as u8;
        Some((Anchor::Left, col, row))
    } else {
        let col = ((px_dip - right_start + g.gap / 2).div_euclid(step)).clamp(0, (2u8.saturating_sub(w)) as i32) as u8;
        Some((Anchor::Right, col, row))
    }
}

pub(crate) fn place_error_text(err: PlaceError) -> &'static str {
    match err {
        PlaceError::NoSpace => t!("Нет свободного места на сетке. Скройте или уменьшите виджет.", "No free space on the grid. Hide or shrink a widget.", tw: "網格沒有足夠空間。請隱藏或縮小微件。"),
        PlaceError::InvalidSize => t!("Этот размер недоступен для выбранного виджета.", "This size isn't available for this widget.", tw: "此微件不支援該大小。"),
        PlaceError::OutOfBounds => t!("Виджет выходит за границы сетки.", "Widget extends outside the grid.", tw: "微件超出網格範圍。"),
        PlaceError::Collision => t!("Недостаточно места: позиция занята другим виджетом.", "Not enough room: overlaps another widget.", tw: "空間不足：與其他微件重疊。"),
        PlaceError::NotFound => t!("Виджет не найден.", "Widget not found.", tw: "找不到微件。"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esc_layers_follow_cancel_popover_gallery_confirm_exit() {
        assert_eq!(resolve_esc(true, true, true, true), EscAction::CancelDrag);
        assert_eq!(resolve_esc(false, true, true, true), EscAction::ClosePopover);
        assert_eq!(resolve_esc(false, false, true, true), EscAction::CloseGallery);
        assert_eq!(resolve_esc(false, false, false, true), EscAction::ConfirmDiscard);
        assert_eq!(resolve_esc(false, false, false, false), EscAction::ExitDiscard);
    }

    #[test]
    fn drag_threshold_uses_max_of_system_and_5dip() {
        assert!(!exceeds_drag_threshold(4, 3, 4, 4, 5));
        assert!(exceeds_drag_threshold(5, 0, 4, 4, 5));
        assert!(exceeds_drag_threshold(0, -6, 6, 6, 5));
        assert!(!exceeds_drag_threshold(5, 5, 6, 6, 5));
    }

    #[test]
    fn hit_grid_slot_maps_left_and_right_sides_at_1080p() {
        assert_eq!(hit_grid_slot([0, 0, 1920, 1080], 96, 40, 120, 1, 1), Some((Anchor::Left, 0, 0)));
        assert_eq!(hit_grid_slot([0, 0, 1920, 1080], 96, 1750, 300, 1, 1), Some((Anchor::Right, 1, 1)));
    }

    #[test]
    fn stack_center_hit_checks_central_60_percent_and_same_size() {
        let r = RECT { left: 100, top: 100, right: 200, bottom: 200 };
        assert!(is_stack_center_hit(r, 150, 150));
        assert!(is_stack_center_hit(r, 120, 120));
        assert!(is_stack_center_hit(r, 180, 180));
        assert!(!is_stack_center_hit(r, 110, 150));
        assert!(!is_stack_center_hit(r, 190, 150));
        assert!(!is_stack_center_hit(r, 150, 110));
        assert!(!is_stack_center_hit(r, 150, 190));

        let mut p = Profile::default();
        p.widgets.push(WidgetInstance::new("a", winrust_common::luna::WidgetKind::Photo, Anchor::Left, 0, 0, 1, 1));
        p.widgets.push(WidgetInstance::new("b", winrust_common::luna::WidgetKind::Photo, Anchor::Left, 1, 0, 1, 1));
        p.widgets.push(WidgetInstance::new("c", winrust_common::luna::WidgetKind::Photo, Anchor::Left, 0, 1, 2, 1));
        let mon = [0, 0, 1920, 1080];
        let br = slot_rect(mon, 96, &p.widgets[1], Anchor::Left, 1, 0);
        let hit = find_stack_target(&p, "a", 1, 1, mon, 96, (br.left + br.right) / 2, (br.top + br.bottom) / 2);
        assert_eq!(hit.map(|(id, _)| id), Some("b".into()));
        let cr = slot_rect(mon, 96, &p.widgets[2], Anchor::Left, 0, 1);
        assert!(find_stack_target(&p, "a", 1, 1, mon, 96, (cr.left + cr.right) / 2, (cr.top + cr.bottom) / 2).is_none());
    }
}
