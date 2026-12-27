//! Stack indicator pill (dots + prev/next arrows) and stack cycling dispatch (`B12`).
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::luna::{StackGroup, StackSelect, stacks, tokens};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::{DT_CENTER, DT_SINGLELINE, DT_VCENTER}};

use super::{
    host::{HOST, sync},
    state::{HitAction, HitRegion, STATE},
    surface::{Canvas, Palette},
};

pub(super) fn stack_meta_for(stk: &[StackGroup], widget_id: &str) -> Option<(String, usize, usize)> {
    let g = stacks::stack_of(stk, widget_id)?;
    if g.ordered_ids.len() < 2 { return None; }
    let idx = g.ordered_ids.iter().position(|m| m == &g.active_id).unwrap_or(0);
    Some((g.id.clone(), idx, g.ordered_ids.len()))
}

pub(super) fn draw_stack_indicator(
    c: &Canvas,
    pal: &Palette,
    group: &StackGroup,
    hits: &mut Vec<HitRegion>,
) -> Option<RECT> {
    let n = group.ordered_ids.len();
    if n < 2 { return None; }
    let active_idx = group.ordered_ids.iter().position(|m| m == &group.active_id).unwrap_or(0);
    let arrow_w = c.px(16).max(14);
    let dot_step = c.px(10).max(8);
    let pad_x = c.px(4);
    let pill_h = c.px(18).max(16);
    let pill_w = arrow_w * 2 + (n as i32) * dot_step + pad_x * 2;
    let x0 = (c.w - pill_w) / 2;
    let y0 = c.h - pill_h - c.px(5);
    let pr = RECT { left: x0, top: y0, right: x0 + pill_w, bottom: y0 + pill_h };

    c.fill_round_rect(x0 as f32, y0 as f32, pill_w as f32, pill_h as f32, pill_h as f32 * 0.5, tokens::argb(0x0A0B10, 178));
    c.stroke_round_rect(x0 as f32, y0 as f32, pill_w as f32, pill_h as f32, pill_h as f32 * 0.5, 1.0, tokens::argb(0xFFFFFF, 44));

    let prev_r = RECT { left: x0, top: y0, right: x0 + arrow_w + pad_x, bottom: y0 + pill_h };
    c.draw_text("‹", prev_r, c.px(12), 600, pal.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    hits.push(HitRegion { rect: prev_r, action: HitAction::StackStep(-1) });

    let dots_x = x0 + arrow_w + pad_x;
    let cy = y0 as f32 + pill_h as f32 * 0.5;
    for (i, member_id) in group.ordered_ids.iter().enumerate() {
        let cx = dots_x as f32 + (i as f32 + 0.5) * dot_step as f32;
        let is_act = i == active_idx;
        let r = if is_act { c.px(3).max(3) as f32 } else { c.px(2).max(2) as f32 };
        let col = if is_act { tokens::argb(pal.accent, 255) } else { tokens::argb(pal.fg, 120) };
        c.fill_circle(cx, cy, r, col);
        let dr = RECT {
            left: dots_x + i as i32 * dot_step,
            top: y0,
            right: dots_x + (i as i32 + 1) * dot_step,
            bottom: y0 + pill_h,
        };
        hits.push(HitRegion { rect: dr, action: HitAction::StackSelect(member_id.clone()) });
    }

    let next_r = RECT { left: x0 + pill_w - arrow_w - pad_x, top: y0, right: x0 + pill_w, bottom: y0 + pill_h };
    c.draw_text("›", next_r, c.px(12), 600, pal.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    hits.push(HitRegion { rect: next_r, action: HitAction::StackStep(1) });
    Some(pr)
}

pub(super) fn apply_stack_select(widget_id: &str, sel: StackSelect<'_>) -> bool {
    let info = HOST.with_borrow(|h| {
        let prof = h.profile.clone()?;
        let sid = stacks::stack_of(&prof.stacks, widget_id)?.id.clone();
        Some((h.desktop_hwnd, prof, sid, h.edit.is_some()))
    });
    let Some((desk, mut prof, sid, in_edit)) = info else { return false; };
    if in_edit {
        let res = crate::luna::editor::session::mutate_draft(|d| d.stack_select(&sid, sel));
        return matches!(res, Some(Ok(_)));
    }
    let Some(s) = prof.stacks.iter_mut().find(|s| s.id == sid) else { return false; };
    match sel {
        StackSelect::Active(mid) => {
            if !s.ordered_ids.iter().any(|m| m == mid) { return false; }
            s.active_id = mid.to_string();
        }
        StackSelect::Step(delta) => {
            let cur = s.ordered_ids.iter().position(|m| m == &s.active_id).unwrap_or(0) as isize;
            let next = (cur + delta).rem_euclid(s.ordered_ids.len() as isize) as usize;
            s.active_id = s.ordered_ids[next].clone();
        }
    }
    let _ = winrust_common::luna::commit_draft(&prof).map(|p| prof = p);
    if let Some(active_id) = prof.stacks.iter().find(|s| s.id == sid).map(|s| s.active_id.clone()) {
        let hwnd = HOST.with_borrow(|h| h.wins.get(&active_id).map(|w| w.hwnd));
        if let Some(hwnd) = hwnd {
            let delta = match sel { StackSelect::Step(d) => d, StackSelect::Active(_) => 1 };
            unsafe { super::host_anim::on_stack_step(hwnd, &active_id, delta); }
        }
    }
    sync(desk, &prof, None);
    true
}

pub(super) fn wheel_hits_stack(id: &str, lx: i32, ly: i32) -> bool {
    STATE.with_borrow(|s| {
        s.stack_rects.get(id).is_some_and(|r| lx >= r.left && lx < r.right && ly >= r.top && ly < r.bottom)
    })
}
