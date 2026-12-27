//! Keyboard navigation (free DIP nudge) and preset layout reset for Luna edit mode.
use winrust_common::{
    luna::{self, grid::{DraftEditor, MoveOutcome}, presets},
    t,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RIGHT, VK_TAB, VK_UP},
        WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW},
    },
};

use super::{
    drag_guide, gallery, popover, session,
    session_math::{EscAction, monitor_dip, place_error_text, resolve_esc},
    ui_util,
};

pub(crate) fn reset_to_preset_layout(h: HWND) {
    let mut p = luna::load();
    p.widgets = presets::preset_widgets(&p.profile_id);
    p.stacks.clear();
    if session::is_active() {
        session::mutate_draft(|d| {
            *d = DraftEditor::enter(&p);
        });
        session::clear_selection_and_error();
    } else if let Err(e) = luna::commit_draft(&p) {
        crate::warn(h, &e.to_string());
    } else {
        super::super::sync(h);
    }
}

pub(crate) fn on_key(vk: u32, shift: bool, ctrl: bool) -> bool {
    if !session::is_active() { return false; }
    if vk == VK_ESCAPE as u32 {
        let dragging = drag_guide::is_placing() || session::is_drag_started();
        match resolve_esc(dragging, popover::is_open(), gallery::is_open(), session::is_dirty()) {
            EscAction::CancelDrag => { drag_guide::close(); session::cancel_drag(); }
            EscAction::ClosePopover => popover::close(),
            EscAction::CloseGallery => gallery::close(),
            EscAction::ConfirmDiscard => {
                let h = session::desktop_hwnd();
                let title = crate::w(t!("Отменить изменения?", "Discard changes?", tw: "捨棄變更？"));
                let body = crate::w(t!("Несохранённые изменения расположения будут потеряны.", "Unsaved layout changes will be lost.", tw: "未儲存的版面變更將會遺失。"));
                if unsafe { MessageBoxW(h, body.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONQUESTION) } == IDYES {
                    session::exit_edit(h, false);
                }
            }
            EscAction::ExitDiscard => session::exit_edit(session::desktop_hwnd(), false),
        }
        return true;
    }
    if ctrl && vk == b'Z' as u32 { session::mutate_draft(|d| { d.undo(); }); return true; }
    if ctrl && vk == b'Y' as u32 { session::mutate_draft(|d| { d.redo(); }); return true; }
    if vk == VK_TAB as u32 {
        session::cycle_selection(shift);
        return true;
    }
    let dir = match vk as u16 {
        VK_LEFT => (-1i32, 0i32),
        VK_RIGHT => (1, 0),
        VK_UP => (0, -1),
        VK_DOWN => (0, 1),
        _ => return false,
    };
    let Some(id) = session::selected_id() else { return false; };
    let step = if shift { 24 } else { 8 };
    let (mon, dpi) = ui_util::primary_monitor();
    let (mw, mh) = monitor_dip(mon, dpi);
    let outcome = session::mutate_draft(|d| d.nudge_free(&id, dir.0 * step, dir.1 * step, mw, mh));
    if outcome == Some(MoveOutcome::Blocked) {
        session::set_error(Some(t!("Край экрана или недостаточно места.", "Screen edge or not enough room.", tw: "已達螢幕邊界或空間不足。").into()));
    } else if outcome.is_none() {
        let _ = place_error_text;
    }
    true
}
