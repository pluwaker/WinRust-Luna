//! Widget stack groups (B12): invariants, serialization, overlap checks, and editor operations.
use std::collections::{BTreeMap, BTreeSet};

use super::grid::{PlaceError, StackSelect};
use super::grid_ops::find_first_slot;
use super::schema::{ParseError, Profile};
use super::schema_widget::{Anchor, WidgetInstance, is_safe_id};

pub const MAX_STACK_MEMBERS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackGroup {
    pub id: String,
    pub ordered_ids: Vec<String>,
    pub active_id: String,
}

pub fn stack_of<'a>(stacks: &'a [StackGroup], widget_id: &str) -> Option<&'a StackGroup> {
    stacks.iter().find(|s| s.ordered_ids.iter().any(|m| m == widget_id))
}

pub fn same_stack(stacks: &[StackGroup], a: &str, b: &str) -> bool {
    a == b || stack_of(stacks, a).is_some_and(|s| s.ordered_ids.iter().any(|m| m == b))
}

pub fn is_widget_active_in_stack(stacks: &[StackGroup], widget_id: &str) -> bool {
    stack_of(stacks, widget_id).is_none_or(|s| s.active_id == widget_id)
}

pub fn validate_stacks(stacks: &[StackGroup], widgets: &[WidgetInstance]) -> Result<(), String> {
    let by_id: BTreeMap<&str, &WidgetInstance> = widgets.iter().map(|w| (w.id.as_str(), w)).collect();
    let mut stack_ids = BTreeSet::new();
    let mut assigned = BTreeSet::new();
    for s in stacks {
        if !is_safe_id(&s.id) || !stack_ids.insert(s.id.as_str()) {
            return Err(format!("invalid or duplicate stack id: {}", s.id));
        }
        if s.ordered_ids.len() < 2 {
            return Err(format!("stack {} must have at least 2 members", s.id));
        }
        if s.ordered_ids.len() > MAX_STACK_MEMBERS {
            return Err(format!("stack {} exceeds max {MAX_STACK_MEMBERS} members", s.id));
        }
        if !s.ordered_ids.iter().any(|m| m == &s.active_id) {
            return Err(format!("stack {} active_id {} not in members", s.id, s.active_id));
        }
        let mut slot: Option<(Anchor, u8, u8, u8, u8)> = None;
        for m in &s.ordered_ids {
            if !is_safe_id(m) {
                return Err(format!("unsafe member id {m} in stack {}", s.id));
            }
            if stack_ids.contains(m.as_str()) || stacks.iter().any(|o| o.id == *m) {
                return Err(format!("nested stack rejected: {m} in {}", s.id));
            }
            if !assigned.insert(m.as_str()) {
                return Err(format!("widget {m} belongs to multiple stacks"));
            }
            let w = by_id.get(m.as_str()).ok_or_else(|| format!("missing widget {m} for stack {}", s.id))?;
            let ws = (w.anchor, w.col, w.row, w.w, w.h);
            match slot {
                None => slot = Some(ws),
                Some(expected) if expected != ws => {
                    return Err(format!("stack {} member {m} geometry mismatch", s.id));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

/// Validates no overlap except strictly among members of the same `StackGroup` (B12),
/// or when either widget is freely positioned in DIP (`pos_x_dip.is_some()`).
pub fn validate_no_overlap_with_stacks(widgets: &[WidgetInstance], stacks: &[StackGroup]) -> Result<(), String> {
    for i in 0..widgets.len() {
        if !widgets[i].visible { continue; }
        for j in (i + 1)..widgets.len() {
            if !widgets[j].visible { continue; }
            if widgets[i].is_free_positioned() || widgets[j].is_free_positioned() { continue; }
            if widgets[i].overlaps(&widgets[j]) && !same_stack(stacks, &widgets[i].id, &widgets[j].id) {
                return Err(format!("overlapping widgets: {} and {}", widgets[i].id, widgets[j].id));
            }
        }
    }
    Ok(())
}

pub(super) fn parse_stack_entries(raw: &BTreeMap<usize, BTreeMap<String, String>>) -> Result<Vec<StackGroup>, ParseError> {
    let mut out = Vec::with_capacity(raw.len());
    for (&idx, map) in raw {
        let req = |f: &str| map.get(f).map(String::as_str).ok_or_else(|| ParseError::Malformed(format!("missing st.{idx}.{f}")));
        let id = req("id")?.to_string();
        let active_id = req("active")?.to_string();
        let members: Vec<String> = req("members")?.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
        out.push(StackGroup { id, ordered_ids: members, active_id });
    }
    Ok(out)
}

pub(super) fn fmt_stacks(out: &mut String, stacks: &[StackGroup]) {
    for (idx, s) in stacks.iter().enumerate() {
        out.push_str(&format!(
            "st.{idx}.id={}\nst.{idx}.active={}\nst.{idx}.members={}\n",
            s.id, s.active_id, s.ordered_ids.join(","),
        ));
    }
}

fn next_stack_id(stacks: &[StackGroup]) -> String {
    let mut n = 1usize;
    loop {
        let cand = format!("stack-{n}");
        if stacks.iter().all(|s| s.id != cand) { return cand; }
        n += 1;
    }
}

pub(super) fn stack_widgets(draft: &mut Profile, drag_id: &str, target_id: &str) -> Result<String, PlaceError> {
    if drag_id == target_id { return Err(PlaceError::Collision); }
    let drag_idx = draft.widgets.iter().position(|w| w.id == drag_id).ok_or(PlaceError::NotFound)?;
    let target_idx = draft.widgets.iter().position(|w| w.id == target_id).ok_or(PlaceError::NotFound)?;
    let target_geom = {
        let t = &draft.widgets[target_idx];
        (t.anchor, t.col, t.row, t.w, t.h, t.visible)
    };
    let drag_pos = draft.stacks.iter().position(|s| s.ordered_ids.iter().any(|m| m == drag_id));
    let target_pos = draft.stacks.iter().position(|s| s.ordered_ids.iter().any(|m| m == target_id));
    // Reject nesting (stack-into-stack) and duplicate membership.
    if let (Some(dp), Some(tp)) = (drag_pos, target_pos) {
        if dp == tp { return Ok(draft.stacks[tp].id.clone()); }
        return Err(PlaceError::Collision);
    }
    if drag_pos.is_some() { return Err(PlaceError::Collision); }
    // Align drag geometry strictly to target's (anchor, col, row, w, h).
    if !draft.widgets[drag_idx].kind.allowed_sizes().contains(&(target_geom.3, target_geom.4)) {
        return Err(PlaceError::InvalidSize);
    }
    let stack_id = if let Some(tp) = target_pos {
        if draft.stacks[tp].ordered_ids.len() >= MAX_STACK_MEMBERS {
            return Err(PlaceError::Collision);
        }
        let s = &mut draft.stacks[tp];
        s.ordered_ids.push(drag_id.to_string());
        s.active_id = drag_id.to_string();
        s.id.clone()
    } else {
        let id = next_stack_id(&draft.stacks);
        draft.stacks.push(StackGroup {
            id: id.clone(),
            ordered_ids: vec![target_id.to_string(), drag_id.to_string()],
            active_id: drag_id.to_string(),
        });
        id
    };
    let d = &mut draft.widgets[drag_idx];
    d.anchor = target_geom.0;
    d.col = target_geom.1;
    d.row = target_geom.2;
    d.w = target_geom.3;
    d.h = target_geom.4;
    d.visible = target_geom.5;
    Ok(stack_id)
}

pub(super) fn stack_select(draft: &mut Profile, stack_id: &str, sel: StackSelect<'_>) -> Result<String, PlaceError> {
    let s = draft.stacks.iter_mut().find(|s| s.id == stack_id).ok_or(PlaceError::NotFound)?;
    if s.ordered_ids.is_empty() { return Err(PlaceError::NotFound); }
    match sel {
        StackSelect::Active(id) => {
            if !s.ordered_ids.iter().any(|m| m == id) { return Err(PlaceError::NotFound); }
            s.active_id = id.to_string();
        }
        StackSelect::Step(delta) => {
            let cur = s.ordered_ids.iter().position(|m| m == &s.active_id).unwrap_or(0) as isize;
            let next = (cur + delta).rem_euclid(s.ordered_ids.len() as isize) as usize;
            s.active_id = s.ordered_ids[next].clone();
        }
    }
    Ok(s.active_id.clone())
}

pub(super) fn stack_reorder(draft: &mut Profile, stack_id: &str, member_id: &str, delta: isize) -> Result<(), PlaceError> {
    let s = draft.stacks.iter_mut().find(|s| s.id == stack_id).ok_or(PlaceError::NotFound)?;
    let pos = s.ordered_ids.iter().position(|m| m == member_id).ok_or(PlaceError::NotFound)?;
    let len = s.ordered_ids.len();
    let dest = (pos as isize + delta).clamp(0, len.saturating_sub(1) as isize) as usize;
    if pos != dest {
        let item = s.ordered_ids.remove(pos);
        s.ordered_ids.insert(dest, item);
    }
    Ok(())
}

pub(super) fn stack_extract(draft: &mut Profile, member_id: &str, target_slot: Option<(Anchor, u8, u8)>) -> Result<(Anchor, u8, u8), PlaceError> {
    let s_idx = draft.stacks.iter().position(|s| s.ordered_ids.iter().any(|m| m == member_id)).ok_or(PlaceError::NotFound)?;
    let w_idx = draft.widgets.iter().position(|w| w.id == member_id).ok_or(PlaceError::NotFound)?;
    let cur = draft.widgets[w_idx].clone();
    let (anchor, col, row) = if let Some((a, c, r)) = target_slot {
        let mut probe = cur.clone();
        probe.anchor = a; probe.col = c; probe.row = r; probe.visible = true;
        if !probe.fits_grid() { return Err(PlaceError::OutOfBounds); }
        let busy = draft.widgets.iter().enumerate().any(|(i, o)| i != w_idx && o.visible && probe.overlaps(o));
        if busy { return Err(PlaceError::Collision); }
        (a, c, r)
    } else {
        let alt = if cur.anchor == Anchor::Left { Anchor::Right } else { Anchor::Left };
        find_first_slot(&draft.widgets, cur.anchor, cur.w, cur.h).map(|(c, r)| (cur.anchor, c, r))
            .or_else(|| find_first_slot(&draft.widgets, alt, cur.w, cur.h).map(|(c, r)| (alt, c, r)))
            .ok_or(PlaceError::NoSpace)?
    };
    let w = &mut draft.widgets[w_idx];
    w.anchor = anchor; w.col = col; w.row = row; w.visible = true;
    detach_from_stack(&mut draft.stacks, s_idx, member_id);
    Ok((anchor, col, row))
}

pub(super) fn detach_from_stack(stacks: &mut Vec<StackGroup>, s_idx: usize, member_id: &str) {
    let s = &mut stacks[s_idx];
    s.ordered_ids.retain(|m| m != member_id);
    if s.ordered_ids.len() <= 1 {
        stacks.remove(s_idx);
    } else if s.active_id == member_id {
        s.active_id = s.ordered_ids[0].clone();
    }
}

pub(super) fn move_stack_members(widgets: &mut [WidgetInstance], stack: &StackGroup, anchor: Anchor, col: u8, row: u8) {
    for id in &stack.ordered_ids {
        if let Some(w) = widgets.iter_mut().find(|w| &w.id == id) {
            w.anchor = anchor; w.col = col; w.row = row;
        }
    }
}
