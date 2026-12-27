//! Smart edge-anchored resize and free-slot search helpers for the Luna grid (A07, A10).
use super::grid::PlaceError;
use super::schema_widget::{Anchor, GRID_ROWS, WidgetInstance, WidgetKind};

/// Finds the first non-overlapping `(col, row)` slot for a `w × h` widget on `anchor` (top-to-bottom, left-to-right).
pub fn find_first_slot(widgets: &[WidgetInstance], anchor: Anchor, w: u8, h: u8) -> Option<(u8, u8)> {
    let max_c = anchor.max_cols();
    if w == 0 || h == 0 || w > max_c || h > GRID_ROWS { return None; }
    for row in 0..=(GRID_ROWS - h) {
        for col in 0..=(max_c - w) {
            let probe = WidgetInstance::new("_", WidgetKind::Photo, anchor, col, row, w, h);
            let free = widgets.iter().all(|o| !o.visible || !probe.overlaps(o));
            if free { return Some((col, row)); }
        }
    }
    None
}

fn overlaps_other(widgets: &[WidgetInstance], idx: usize, candidate: &WidgetInstance) -> bool {
    widgets.iter().enumerate().any(|(i, other)| i != idx && other.visible && candidate.overlaps(other))
}

/// Computes the nearest valid non-overlapping `(new_col, new_row)` when resizing `widgets[idx]` to `nw × nh` (A07).
/// Tries `(col, row)` first, then shifts left up to `nw - 1`, then up up to `nh - 1`, then combined left+up shifts,
/// always keeping the original `(col, row)` cell inside the new rect and never moving any neighbor.
pub fn resize_candidate(widgets: &[WidgetInstance], idx: usize, nw: u8, nh: u8) -> Result<(u8, u8), PlaceError> {
    let cur = widgets.get(idx).ok_or(PlaceError::NotFound)?;
    if !cur.kind.allowed_sizes().contains(&(nw, nh)) { return Err(PlaceError::InvalidSize); }

    let max_dc = nw.saturating_sub(1).min(cur.col);
    let max_dr = nh.saturating_sub(1).min(cur.row);
    let mut candidates: Vec<(u8, u8)> = Vec::new();
    candidates.push((cur.col, cur.row));
    for dc in 1..=max_dc { candidates.push((cur.col - dc, cur.row)); }
    for dr in 1..=max_dr { candidates.push((cur.col, cur.row - dr)); }
    let mut diag = Vec::new();
    for dc in 1..=max_dc {
        for dr in 1..=max_dr { diag.push((cur.col - dc, cur.row - dr, dc as u16 + dr as u16)); }
    }
    diag.sort_by_key(|&(_, _, dist)| dist);
    for (c, r, _) in diag { candidates.push((c, r)); }

    let mut saw_fit = false;
    for (nc, nr) in candidates {
        let mut probe = cur.clone();
        probe.col = nc;
        probe.row = nr;
        probe.w = nw;
        probe.h = nh;
        if !probe.fits_grid() { continue; }
        saw_fit = true;
        if !probe.visible || !overlaps_other(widgets, idx, &probe) {
            return Ok((nc, nr));
        }
    }
    Err(if saw_fit { PlaceError::Collision } else { PlaceError::OutOfBounds })
}

pub(super) fn apply_move_free(widgets: &mut [WidgetInstance], stacks: &[super::stacks::StackGroup], id: &str, x_dip: i32, y_dip: i32) {
    if let Some(st) = super::stacks::stack_of(stacks, id).cloned() {
        for mid in &st.ordered_ids {
            if let Some(m) = widgets.iter_mut().find(|w| &w.id == mid) {
                m.pos_x_dip = Some(x_dip);
                m.pos_y_dip = Some(y_dip);
            }
        }
    } else if let Some(w) = widgets.iter_mut().find(|w| w.id == id) {
        w.pos_x_dip = Some(x_dip);
        w.pos_y_dip = Some(y_dip);
    }
}

pub(super) fn clamp_nudge_free(w: &WidgetInstance, dx_dip: i32, dy_dip: i32, mon_w_dip: i32, mon_h_dip: i32) -> (i32, i32) {
    let [cx, cy, cw, ch] = super::layout::widget_rect_dip(mon_w_dip, mon_h_dip, w);
    (cx.saturating_add(dx_dip).clamp(0, (mon_w_dip.max(0) - cw).max(0)), cy.saturating_add(dy_dip).clamp(0, (mon_h_dip.max(0) - ch).max(0)))
}
