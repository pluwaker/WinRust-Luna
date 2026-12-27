//! Transactional edit-mode session owning `DraftEditor`, drag-and-drop, keyboard nav, and atomic save.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, time::Instant};
use winrust_common::{
    luna::{self, Anchor, Profile, WidgetInstance, WidgetKind, grid::{DraftEditor, EditOverlay, MoveOutcome}},
    t, tf,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RIGHT, VK_TAB, VK_UP},
        WindowsAndMessaging::{GetSystemMetrics, IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW, SM_CXDRAG, SM_CYDRAG},
    },
};

use super::{drag_guide, gallery, popover, session_math::{EscAction, STACK_HOLD_MS, drag_guide_data, exceeds_drag_threshold, find_stack_target, hit_grid_slot, place_slots, resolve_esc, slot_rect}, topbar, ui_util};
pub(crate) use super::session_math::place_error_text;

#[derive(Clone)]
struct DragState { widget_id: String, start_x: i32, start_y: i32, started: bool, w: u8, h: u8, stack_hover: Option<(String, Instant)>, last_pt: POINT }
struct SessionState { desktop_hwnd: HWND, draft: DraftEditor, overlay: EditOverlay, drag: Option<DragState>, error: Option<String>, pending_custom: HashMap<String, (String, String)> }
thread_local! { static SESSION: RefCell<Option<SessionState>> = const { RefCell::new(None) }; }

fn apply_pending_custom(p: &mut Profile, meta: &HashMap<String, (String, String)>) {
    if meta.is_empty() { return; }
    for w in &mut p.widgets {
        if w.kind == WidgetKind::Custom {
            if let Some((cid, title)) = meta.get(&w.id) { w.content_id = cid.clone(); w.title = title.clone(); }
        }
    }
}

pub(crate) fn is_active() -> bool { SESSION.with_borrow(|s| s.is_some()) }
pub(crate) fn is_dirty() -> bool { SESSION.with_borrow(|s| s.as_ref().is_some_and(|st| st.draft.is_dirty())) }
pub(crate) fn last_error() -> Option<String> { SESSION.with_borrow(|s| s.as_ref().and_then(|st| st.error.clone())) }
pub(crate) fn overlay() -> Option<EditOverlay> { SESSION.with_borrow(|s| s.as_ref().map(|st| st.overlay.clone())) }
pub(crate) fn draft_profile() -> Option<Profile> {
    SESSION.with_borrow(|s| s.as_ref().map(|st| { let mut p = st.draft.profile().clone(); apply_pending_custom(&mut p, &st.pending_custom); p }))
}
pub(crate) fn desktop_hwnd() -> HWND { SESSION.with_borrow(|s| s.as_ref().map_or(std::ptr::null_mut(), |st| st.desktop_hwnd)) }
pub(crate) fn find_widget(id: &str) -> Option<WidgetInstance> { draft_profile()?.widgets.into_iter().find(|w| w.id == id) }

pub(crate) fn set_error(msg: Option<String>) {
    SESSION.with_borrow_mut(|s| if let Some(st) = s.as_mut() { st.error = msg; });
    topbar::refresh();
}

pub(crate) fn mutate_draft<R>(f: impl FnOnce(&mut DraftEditor) -> R) -> Option<R> {
    let res = SESSION.with_borrow_mut(|s| { let st = s.as_mut()?; st.error = None; Some(f(&mut st.draft)) });
    notify_ui();
    res
}

fn notify_ui() {
    topbar::refresh();
    gallery::refresh();
    let h = desktop_hwnd();
    if !h.is_null() { super::super::sync(h); }
}

pub(crate) fn enter_edit(h: HWND) {
    if !crate::desk() || h.is_null() { return; }
    if is_active() { topbar::show(h); return; }
    let profile = luna::load();
    SESSION.with_borrow_mut(|s| *s = Some(SessionState { desktop_hwnd: h, draft: DraftEditor::enter(&profile), overlay: EditOverlay::default(), drag: None, error: None, pending_custom: HashMap::new() }));
    luna::broadcast_cmd_lp(luna::CMD_EDIT_STATE, 1);
    topbar::show(h);
    super::super::sync(h);
}

pub(crate) fn open_gallery(h: HWND) {
    if !crate::desk() || h.is_null() { return; }
    if !is_active() { enter_edit(h); }
    gallery::show(h);
}

pub(crate) fn exit_edit(h: HWND, commit: bool) {
    if commit {
        if let Some(p) = draft_profile() {
            if let Err(e) = luna::commit_draft(&p) {
                let msg = tf!("Не удалось сохранить: {}", "Couldn't save layout: {}", tw: "無法儲存版面：{}", e);
                set_error(Some(msg.clone()));
                crate::warn(h, &msg);
                return;
            }
        }
    }
    drag_guide::close(); popover::close(); gallery::close(); topbar::close();
    if SESSION.with_borrow_mut(|s| s.take().is_some()) { luna::broadcast_cmd_lp(luna::CMD_EDIT_STATE, 0); }
    let target = if !h.is_null() { h } else { desktop_hwnd() };
    if !target.is_null() { super::super::sync(target); }
}

pub(crate) fn on_destroy() {
    drag_guide::close(); popover::close(); gallery::close(); topbar::close();
    if SESSION.with_borrow_mut(|s| s.take().is_some()) { luna::broadcast_cmd_lp(luna::CMD_EDIT_STATE, 0); }
}

pub(crate) fn on_pointer_down(h: HWND, widget_id: &str, pt: POINT) {
    if !is_active() { enter_edit(h); }
    drag_guide::close(); popover::close();
    let changed = SESSION.with_borrow_mut(|s| {
        let st = s.as_mut()?;
        let w = st.draft.profile().widgets.iter().find(|w| w.id == widget_id)?;
        st.overlay.selected_id = Some(widget_id.to_string());
        st.drag = Some(DragState { widget_id: widget_id.to_string(), start_x: pt.x, start_y: pt.y, started: false, w: w.w, h: w.h, stack_hover: None, last_pt: pt });
        Some(())
    });
    if changed.is_some() { notify_ui(); }
}

pub(crate) fn on_pointer_move(pt: POINT) {
    let (mon, dpi) = ui_util::primary_monitor();
    let (sys_x, sys_y) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
    let min_5 = ui_util::sc(5, dpi);
    let guide_info = SESSION.with_borrow_mut(|s| {
        let st = s.as_mut()?;
        let d = st.drag.as_mut()?;
        if !d.started {
            if !exceeds_drag_threshold(pt.x - d.start_x, pt.y - d.start_y, sys_x, sys_y, min_5) { return None; }
            d.started = true;
        }
        d.last_pt = pt;
        let (mut ov, origin, mut preview) = drag_guide_data(st.draft.profile(), &d.widget_id, mon, dpi, pt.x, pt.y, d.w, d.h)?;
        let mut stack_label = None;
        let mut arm_timer = false;
        if let Some((tid, trect)) = find_stack_target(st.draft.profile(), &d.widget_id, d.w, d.h, mon, dpi, pt.x, pt.y) {
            let now = Instant::now();
            match d.stack_hover.as_ref() {
                Some((prev, at)) if prev == &tid => {
                    if now.duration_since(*at).as_millis() as u64 >= STACK_HOLD_MS {
                        stack_label = Some(t!("Сложить", "Stack", tw: "堆疊").to_string());
                        preview = Some((trect, true));
                        ov.forbidden = false;
                    }
                }
                _ => {
                    d.stack_hover = Some((tid, now));
                    arm_timer = true;
                }
            }
        } else {
            d.stack_hover = None;
        }
        ov.active_page = st.overlay.active_page;
        st.overlay = ov;
        Some((st.desktop_hwnd, origin, preview, stack_label, arm_timer))
    });
    if let Some((desk, origin, preview, stack_label, arm_timer)) = guide_info {
        drag_guide::show_drag(desk, mon, dpi, origin, preview, stack_label, arm_timer);
        if !desk.is_null() { super::super::sync(desk); }
    }
}

pub(super) fn on_stack_hold_tick() {
    let pt = SESSION.with_borrow(|s| s.as_ref()?.drag.as_ref().filter(|d| d.started).map(|d| d.last_pt));
    if let Some(p) = pt { on_pointer_move(p); }
}

fn clear_drag() -> Option<DragState> {
    SESSION.with_borrow_mut(|s| {
        let st = s.as_mut()?;
        let d = st.drag.take()?;
        st.overlay.drag_preview = None;
        st.overlay.forbidden = false;
        Some(d)
    })
}

pub(crate) fn on_pointer_up(pt: POINT) {
    let Some(drag) = clear_drag() else { return; };
    let (mon, dpi) = ui_util::primary_monitor();
    if drag.started {
        let stack_drop = drag.stack_hover.as_ref().and_then(|(tid, at)| {
            (at.elapsed().as_millis() as u64 >= STACK_HOLD_MS).then(|| tid.clone())
        });
        if let Some(target_id) = stack_drop {
            SESSION.with_borrow_mut(|s| {
                let Some(st) = s.as_mut() else { return; };
                if let Err(e) = st.draft.stack_widgets(&drag.widget_id, &target_id) {
                    st.error = Some(place_error_text(e).into());
                } else {
                    st.overlay.selected_id = Some(drag.widget_id.clone());
                }
            });
        } else if let Some((a, c, r)) = hit_grid_slot(mon, dpi, pt.x, pt.y, drag.w, drag.h) {
            let blocked = SESSION.with_borrow_mut(|s| {
                let st = s.as_mut()?;
                let b = st.draft.move_or_swap(&drag.widget_id, a, c, r) == MoveOutcome::Blocked;
                st.error = b.then(|| t!("Нельзя переместить виджет сюда.", "Can't move widget here.", tw: "無法將微件移至此處。").into());
                Some(b)
            });
            let _ = blocked;
        }
    }
    drag_guide::close();
    notify_ui();
}

pub(crate) fn on_capture_lost() {
    if clear_drag().is_some() { drag_guide::close(); notify_ui(); }
}

pub(crate) fn start_place_mode(widget_id: &str) {
    let (mon, dpi) = ui_util::primary_monitor();
    let info = SESSION.with_borrow(|s| {
        let st = s.as_ref()?;
        let prof = st.draft.profile();
        let w = prof.widgets.iter().find(|w| w.id == widget_id)?;
        Some((st.desktop_hwnd, slot_rect(mon, dpi, w, w.anchor, w.col, w.row), place_slots(prof, w, mon, dpi)))
    });
    if let Some((desk, origin, slots)) = info {
        drag_guide::show_place(desk, mon, dpi, widget_id.to_string(), origin, slots);
    }
}

pub(crate) fn on_place_pick(widget_id: &str, anchor: Anchor, col: u8, row: u8, valid: bool) {
    let err = t!("Нельзя переместить виджет сюда.", "Can't move widget here.", tw: "無法將微件移至此處。");
    if !valid { set_error(Some(err.into())); return; }
    drag_guide::close();
    if mutate_draft(|d| d.move_or_swap(widget_id, anchor, col, row)) == Some(MoveOutcome::Blocked) {
        set_error(Some(err.into()));
    }
}

pub(crate) fn on_widget_context(h: HWND, widget_id: &str, pt: POINT) {
    if !is_active() { enter_edit(h); }
    SESSION.with_borrow_mut(|s| { if let Some(st) = s.as_mut() { st.overlay.selected_id = Some(widget_id.to_string()); } });
    popover::show(h, widget_id, pt);
}

pub(crate) fn add_widget(kind: WidgetKind, w: u8, h: u8) -> Result<String, String> {
    match mutate_draft(|d| d.add_widget(kind, w, h, Anchor::Left)) {
        Some(Ok(id)) => {
            SESSION.with_borrow_mut(|s| if let Some(st) = s.as_mut() { st.overlay.selected_id = Some(id.clone()); });
            Ok(id)
        }
        Some(Err(e)) => { let msg = place_error_text(e).to_string(); set_error(Some(msg.clone())); Err(msg) }
        None => Err(t!("Режим правки не активен.", "Edit mode isn't active.", tw: "編輯模式尚未啟用。").into()),
    }
}

pub(crate) fn add_custom_widget(template_id: &str, title: &str, w: u8, h: u8) -> Result<String, String> {
    let id = add_widget(WidgetKind::Custom, w, h)?;
    SESSION.with_borrow_mut(|s| { if let Some(st) = s.as_mut() { st.pending_custom.insert(id.clone(), (template_id.to_string(), title.to_string())); } });
    notify_ui();
    Ok(id)
}

pub(crate) fn on_key(vk: u32, shift: bool, ctrl: bool) -> bool {
    if !is_active() { return false; }
    if vk == VK_ESCAPE as u32 {
        let dragging = drag_guide::is_placing() || SESSION.with_borrow(|s| s.as_ref().is_some_and(|st| st.drag.as_ref().is_some_and(|d| d.started)));
        match resolve_esc(dragging, popover::is_open(), gallery::is_open(), is_dirty()) {
            EscAction::CancelDrag => { drag_guide::close(); let _ = clear_drag(); notify_ui(); }
            EscAction::ClosePopover => popover::close(),
            EscAction::CloseGallery => gallery::close(),
            EscAction::ConfirmDiscard => {
                let h = desktop_hwnd();
                let title = crate::w(t!("Отменить изменения?", "Discard changes?", tw: "捨棄變更？"));
                let body = crate::w(t!("Несохранённые изменения расположения будут потеряны.", "Unsaved layout changes will be lost.", tw: "未儲存的版面變更將會遺失。"));
                if unsafe { MessageBoxW(h, body.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONQUESTION) } == IDYES { exit_edit(h, false); }
            }
            EscAction::ExitDiscard => exit_edit(desktop_hwnd(), false),
        }
        return true;
    }
    if ctrl && vk == b'Z' as u32 { mutate_draft(|d| { d.undo(); }); return true; }
    if ctrl && vk == b'Y' as u32 { mutate_draft(|d| { d.redo(); }); return true; }
    if vk == VK_TAB as u32 {
        SESSION.with_borrow_mut(|s| {
            let Some(st) = s.as_mut() else { return; };
            let vis: Vec<String> = st.draft.profile().widgets.iter().filter(|w| w.visible).map(|w| w.id.clone()).collect();
            if vis.is_empty() { return; }
            let cur = st.overlay.selected_id.as_deref().and_then(|id| vis.iter().position(|x| x == id)).unwrap_or(0);
            st.overlay.selected_id = Some(vis[if shift { (cur + vis.len() - 1) % vis.len() } else { (cur + 1) % vis.len() }].clone());
        });
        notify_ui();
        return true;
    }
    let dir = match vk as u16 { VK_LEFT => (-1i8, 0i8), VK_RIGHT => (1, 0), VK_UP => (0, -1), VK_DOWN => (0, 1), _ => return false };
    let Some(id) = SESSION.with_borrow(|s| s.as_ref().and_then(|st| st.overlay.selected_id.clone())) else { return false; };
    if shift {
        if let Some(Err(e)) = mutate_draft(|d| d.cycle_size(&id, if dir.0 > 0 || dir.1 > 0 { 1 } else { -1 })) { set_error(Some(place_error_text(e).into())); }
    } else if mutate_draft(|d| d.nudge(&id, dir.0, dir.1)) == Some(MoveOutcome::Blocked) {
        set_error(Some(t!("Край сетки или недостаточно места.", "Grid edge or not enough room.", tw: "已達網格邊界或空間不足。").into()));
    }
    true
}
