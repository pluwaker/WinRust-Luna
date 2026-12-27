//! Luna desktop edit-mode session, floating top bar, gallery, popover, and native dialogs.
pub(crate) mod dialogs;
pub(crate) mod drag_guide;
pub(crate) mod gallery;
mod gallery_draw;
mod gallery_meta;
pub(crate) mod normal_menu;
pub(crate) mod popover;
pub(crate) mod session;
mod session_keys;
mod session_math;
pub(crate) mod topbar;
mod ui_util;

mod builder_dialog;
mod city_dialog;
mod crop_dialog;
mod photo_picker;

use winrust_common::luna::{Profile, grid::EditOverlay};
use windows_sys::Win32::Foundation::{HWND, POINT};

pub(crate) fn enter_edit(desktop_hwnd: HWND) {
    session::enter_edit(desktop_hwnd);
}

pub(crate) fn open_gallery(desktop_hwnd: HWND) {
    session::open_gallery(desktop_hwnd);
}

#[allow(dead_code)]
pub(crate) fn exit_edit(desktop_hwnd: HWND, commit: bool) {
    session::exit_edit(desktop_hwnd, commit);
}

pub(crate) fn is_active() -> bool {
    session::is_active()
}

pub(crate) fn overlay() -> Option<EditOverlay> {
    session::overlay()
}

pub(crate) fn draft_profile() -> Option<Profile> {
    session::draft_profile()
}

pub(crate) fn on_destroy() {
    session::on_destroy();
}

#[allow(dead_code)]
pub(crate) fn on_widget_pointer_down(desktop_hwnd: HWND, widget_id: &str, screen_pt: POINT) {
    session::on_pointer_down(desktop_hwnd, widget_id, screen_pt);
}

#[allow(dead_code)]
pub(crate) fn on_widget_pointer_move(screen_pt: POINT) {
    session::on_pointer_move(screen_pt);
}

#[allow(dead_code)]
pub(crate) fn on_widget_pointer_up(screen_pt: POINT) {
    session::on_pointer_up(screen_pt);
}

#[allow(dead_code)]
pub(crate) fn on_capture_lost() {
    session::on_capture_lost();
}

#[allow(dead_code)]
pub(crate) fn on_widget_context(desktop_hwnd: HWND, widget_id: &str, screen_pt: POINT) {
    session::on_widget_context(desktop_hwnd, widget_id, screen_pt);
}

#[allow(dead_code)]
pub(crate) fn on_key(vk: u32, shift: bool, ctrl: bool) -> bool {
    session::on_key(vk, shift, ctrl)
}

pub(crate) fn reset_to_preset_layout(desktop_hwnd: HWND) {
    session::reset_to_preset_layout(desktop_hwnd);
}

#[allow(dead_code)]
pub(crate) fn open_popover(desktop_hwnd: HWND, widget_id: &str, screen_pt: POINT) {
    popover::show(desktop_hwnd, widget_id, screen_pt);
}
