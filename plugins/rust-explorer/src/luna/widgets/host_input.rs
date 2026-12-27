//! Per-widget pointer interaction, hover easing (`ANIM_TIMER_ID = 8`), seek drag, and cursor policy.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, mem::size_of};
use winrust_common::{luna::{self, CMD_MEDIA_SEEK}, motion};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT}, Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::{GetCursorPos, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZEALL, KillTimer, LoadCursorW, SetCursor, SetTimer},
    },
};
use super::{host_anim, state::{HitAction, HitVisual, STATE, pt_in_rect}};

pub(super) const ANIM_TIMER_ID: usize = 8;
const ANIM_INTERVAL_MS: u32 = 16;
const HOVER_STEP_IN: f32 = 0.22;
const HOVER_STEP_OUT: f32 = 0.16;

#[derive(Default)]
pub(crate) struct WidgetInteraction {
    pub hover_idx: Option<usize>, pub pressed_idx: Option<usize>, pub focused_idx: Option<usize>,
    pub hover_t: Vec<f32>, pub tracking_leave: bool, pub seeking: bool,
    pub seek_rect: Option<RECT>, pub seek_permille: Option<i32>, pub anim_running: bool,
}

thread_local! { static INTERACTION: RefCell<HashMap<String, WidgetInteraction>> = RefCell::new(HashMap::new()); }

fn hit_index_at(id: &str, lx: i32, ly: i32) -> Option<(usize, HitAction)> {
    STATE.with_borrow(|s| {
        s.hits.get(id).and_then(|list| {
            list.iter().enumerate().rev().find(|(_, r)| pt_in_rect(r.rect, lx, ly)).map(|(i, r)| (i, r.action.clone()))
        })
    })
}
fn hit_count(id: &str) -> usize { STATE.with_borrow(|s| s.hits.get(id).map_or(0, Vec::len)) }
fn calc_permille(r: RECT, x: i32) -> i32 { (((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0) * 1000.0).round() as i32 }

/// Returns eased hover/pressed/focus visual flags for hit target `idx` on widget `id`.
pub(crate) fn visual_for(id: &str, idx: usize) -> HitVisual {
    INTERACTION.with_borrow(|m| {
        let Some(wi) = m.get(id) else { return HitVisual::default(); };
        HitVisual { hover_t: wi.hover_t.get(idx).copied().unwrap_or(0.0), pressed: wi.pressed_idx == Some(idx), focused: wi.focused_idx == Some(idx) }
    })
}

/// Returns current live hover action on widget `id` (e.g. to reveal row edit/delete icons).
pub(crate) fn hovered_action(id: &str) -> Option<HitAction> {
    let idx = INTERACTION.with_borrow(|m| m.get(id).and_then(|w| w.hover_idx))?;
    STATE.with_borrow(|s| s.hits.get(id).and_then(|l| l.get(idx).map(|r| r.action.clone())))
}

/// Returns `true` when the pointer is currently inside widget `id`'s card bounds.
pub(crate) fn is_card_hovered(id: &str) -> bool {
    INTERACTION.with_borrow(|m| m.get(id).is_some_and(|w| w.tracking_leave))
}

/// Returns active drag-seek fraction (`0..=1000`) while user drags a progress bar.
pub(crate) fn seek_override(id: &str) -> Option<i32> {
    INTERACTION.with_borrow(|m| m.get(id).and_then(|w| if w.seeking { w.seek_permille } else { None }))
}

fn sync_hover_len(wi: &mut WidgetInteraction, n: usize) {
    if wi.hover_t.len() < n { wi.hover_t.resize(n, 0.0); } else if wi.hover_t.len() > n { wi.hover_t.truncate(n); }
}

unsafe fn ensure_anim_timer(hwnd: HWND, id: &str) {
    if !motion::enabled() {
        INTERACTION.with_borrow_mut(|m| {
            if let Some(wi) = m.get_mut(id) {
                for (i, t) in wi.hover_t.iter_mut().enumerate() { *t = if wi.hover_idx == Some(i) { 1.0 } else { 0.0 }; }
                if wi.anim_running { KillTimer(hwnd, ANIM_TIMER_ID); wi.anim_running = false; }
            }
        });
        return;
    }
    let start = INTERACTION.with_borrow_mut(|m| {
        let wi = m.entry(id.to_string()).or_default();
        if wi.anim_running { false } else { wi.anim_running = true; true }
    });
    if start { SetTimer(hwnd, ANIM_TIMER_ID, ANIM_INTERVAL_MS, None); }
}

pub(super) unsafe fn on_mouse_move(hwnd: HWND, id: &str, lx: i32, ly: i32) -> bool {
    let need_track = INTERACTION.with_borrow_mut(|m| {
        let wi = m.entry(id.to_string()).or_default();
        if wi.tracking_leave { false } else { wi.tracking_leave = true; true }
    });
    if need_track {
        let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        let _ = TrackMouseEvent(&mut tme);
    }
    let seeking_pm = INTERACTION.with_borrow_mut(|m| {
        let wi = m.get_mut(id)?;
        if !wi.seeking { return None; }
        let pm = calc_permille(wi.seek_rect?, lx);
        wi.seek_permille = Some(pm); Some(pm)
    });
    if let Some(pm) = seeking_pm { luna::broadcast_cmd_lp(CMD_MEDIA_SEEK, pm as isize); return true; }

    let (n, new_hover) = (hit_count(id), hit_index_at(id, lx, ly).map(|(i, _)| i));
    let changed = INTERACTION.with_borrow_mut(|m| {
        let wi = m.entry(id.to_string()).or_default();
        sync_hover_len(wi, n);
        let c = wi.hover_idx != new_hover; wi.hover_idx = new_hover; c
    });
    if changed {
        ensure_anim_timer(hwnd, id);
        host_anim::on_hover(hwnd, id, new_hover.is_some());
    } else if need_track {
        host_anim::on_hover(hwnd, id, true);
    }
    changed || need_track
}

pub(super) unsafe fn on_mouse_leave(hwnd: HWND, id: &str) -> bool {
    let n = hit_count(id);
    let (was_in, changed) = INTERACTION.with_borrow_mut(|m| {
        let Some(wi) = m.get_mut(id) else { return (false, false); };
        let w_in = wi.tracking_leave;
        wi.tracking_leave = false; sync_hover_len(wi, n);
        let c = wi.hover_idx.is_some() || wi.pressed_idx.is_some();
        wi.hover_idx = None; wi.pressed_idx = None; (w_in, c)
    });
    if changed { ensure_anim_timer(hwnd, id); }
    host_anim::on_hover(hwnd, id, false);
    host_anim::on_press(hwnd, id, false);
    changed || was_in
}

pub(super) unsafe fn on_lbutton_down(hwnd: HWND, id: &str, lx: i32, ly: i32) -> bool {
    let Some((idx, act)) = hit_index_at(id, lx, ly) else { return false; };
    let rect = STATE.with_borrow(|s| s.hits.get(id).and_then(|l| l.get(idx).map(|r| r.rect)));
    let n = hit_count(id);
    INTERACTION.with_borrow_mut(|m| {
        let wi = m.entry(id.to_string()).or_default();
        sync_hover_len(wi, n);
        wi.pressed_idx = Some(idx); wi.focused_idx = Some(idx);
        if act == HitAction::MediaSeek {
            if let Some(r) = rect { wi.seeking = true; wi.seek_rect = Some(r); wi.seek_permille = Some(calc_permille(r, lx)); }
        }
    });
    SetCapture(hwnd);
    host_anim::on_press(hwnd, id, true);
    if act == HitAction::MediaSeek { if let Some(pm) = seek_override(id) { luna::broadcast_cmd_lp(CMD_MEDIA_SEEK, pm as isize); } }
    true
}

pub(super) unsafe fn on_lbutton_up(hwnd: HWND, id: &str, lx: i32, ly: i32) -> (Option<HitAction>, bool) {
    let _ = ReleaseCapture();
    host_anim::on_press(hwnd, id, false);
    let (pressed, seek_pm) = INTERACTION.with_borrow_mut(|m| {
        let Some(wi) = m.get_mut(id) else { return (None, None); };
        let p = wi.pressed_idx.take();
        let sp = if wi.seeking {
            let pm = wi.seek_rect.map(|r| calc_permille(r, lx));
            wi.seeking = false; wi.seek_rect = None; wi.seek_permille = None; pm
        } else { None };
        (p, sp)
    });
    if let Some(pm) = seek_pm { luna::broadcast_cmd_lp(CMD_MEDIA_SEEK, pm as isize); return (None, true); }
    let action = match (pressed, hit_index_at(id, lx, ly)) { (Some(pi), Some((ri, act))) if pi == ri => Some(act), _ => None };
    (action, pressed.is_some())
}

pub(super) fn on_lbutton_dblclk(id: &str, lx: i32, ly: i32) -> Option<HitAction> {
    STATE.with_borrow(|s| s.note_row_rects.get(id).and_then(|rows| rows.iter().find(|(_, r)| pt_in_rect(*r, lx, ly)).map(|(iid, _)| HitAction::NoteEdit(*iid))))
}

/// Advances eased `hover_t` animations and kills `ANIM_TIMER_ID` as soon as a widget settles.
pub(super) unsafe fn on_anim_tick(hwnd: HWND, id: &str) -> bool {
    let instant = !motion::enabled();
    let (dirty, done) = INTERACTION.with_borrow_mut(|m| {
        let Some(wi) = m.get_mut(id) else { return (false, true); };
        let (mut moving, mut changed) = (false, false);
        for (i, t) in wi.hover_t.iter_mut().enumerate() {
            let target = if wi.hover_idx == Some(i) { 1.0 } else { 0.0 };
            if (*t - target).abs() <= 0.01 || instant {
                if (*t - target).abs() > f32::EPSILON { *t = target; changed = true; }
            } else {
                let step = if target > *t { HOVER_STEP_IN } else { HOVER_STEP_OUT };
                *t = if target > *t { (*t + step).min(1.0) } else { (*t - step).max(0.0) };
                changed = true; moving = true;
            }
        }
        if !moving { wi.anim_running = false; }
        (changed, !moving)
    });
    let spring_dirty = host_anim::tick(hwnd, id);
    if done && !spring_dirty {
        // `host_anim::tick` manages KillTimer when springs & karaoke are both idle.
    }
    dirty || spring_dirty
}

pub(super) unsafe fn on_set_cursor(hwnd: HWND, id: &str, edit_mode: bool) -> bool {
    if edit_mode { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL)); return true; }
    let mut pt = POINT::default();
    if GetCursorPos(&mut pt) == 0 { return false; }
    ScreenToClient(hwnd, &mut pt);
    let cursor = match hit_index_at(id, pt.x, pt.y).map(|(_, a)| a) {
        Some(HitAction::NoteFocusInput) => IDC_IBEAM,
        Some(_) => IDC_HAND,
        None => IDC_ARROW,
    };
    SetCursor(LoadCursorW(std::ptr::null_mut(), cursor));
    true
}

pub(super) unsafe fn remove_widget(hwnd: HWND, id: &str) {
    host_anim::remove_widget(id);
    if INTERACTION.with_borrow_mut(|m| m.remove(id).is_some_and(|w| w.anim_running)) { KillTimer(hwnd, ANIM_TIMER_ID); }
}
