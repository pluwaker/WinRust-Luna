//! Luna desktop widget host facade: connects `data`, `widgets`, `editor`, `menu`, and IPC commands.
#![allow(unsafe_op_in_unsafe_fn)]
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use winrust_common::luna::{self, CMD_EDIT_ENTER, CMD_GALLERY_OPEN, CMD_MEDIA_CHANGED, CMD_RELOAD, CMD_SCENE_RELOAD};
use windows_sys::Win32::Foundation::{HWND, POINT};

pub(crate) mod data;
pub(crate) mod editor;
pub(crate) mod menu;
pub(crate) mod scenes;
pub(crate) mod widgets;

use widgets::EditEvent;

static DESKTOP_HWND: AtomicIsize = AtomicIsize::new(0);

fn desk_hwnd(fallback: HWND) -> HWND {
    let h = DESKTOP_HWND.load(Relaxed) as HWND;
    if !h.is_null() { h } else { let s = editor::session::desktop_hwnd(); if !s.is_null() { s } else { fallback } }
}

fn handle_edit_event(ev: EditEvent) {
    let h = editor::session::desktop_hwnd();
    match ev {
        EditEvent::MouseDown { id, screen_pt, .. } => {
            editor::on_widget_pointer_down(h, &id, POINT { x: screen_pt[0], y: screen_pt[1] });
        }
        EditEvent::MouseMove { screen_pt, .. } => {
            editor::on_widget_pointer_move(POINT { x: screen_pt[0], y: screen_pt[1] });
        }
        EditEvent::MouseUp { screen_pt, .. } => {
            editor::on_widget_pointer_up(POINT { x: screen_pt[0], y: screen_pt[1] });
        }
        EditEvent::RightClick { id, screen_pt } => {
            editor::on_widget_context(h, &id, POINT { x: screen_pt[0], y: screen_pt[1] });
        }
        EditEvent::KeyDown { vk, ctrl, shift, .. } => {
            let _ = editor::on_key(vk, shift, ctrl);
        }
        EditEvent::CaptureLost => {
            editor::on_capture_lost();
        }
    }
}

fn handle_weather_setup(hwnd: HWND) {
    editor::dialogs::open_city_dialog(hwnd);
}

fn handle_photo_pick(widget_hwnd: HWND, id: &str) {
    let h = desk_hwnd(widget_hwnd);
    editor::normal_menu::pick_photo_for_widget(widget_hwnd, h, id);
}

fn handle_normal_context(widget_hwnd: HWND, id: &str, pt: [i32; 2]) {
    let h = desk_hwnd(widget_hwnd);
    editor::normal_menu::show_normal_context_menu(h, id, POINT { x: pt[0], y: pt[1] });
}

fn handle_lyrics_import(widget_hwnd: HWND, track_key: &str) {
    if editor::normal_menu::import_lyrics_dialog(widget_hwnd, track_key) {
        widgets::reload_media();
    }
}

fn handle_timer_done(_id: &str, _run_id: u64) {
    luna::broadcast_cmd(luna::CMD_TIMER_DONE);
}

fn install_handlers() {
    widgets::set_edit_handler(Some(handle_edit_event));
    widgets::set_weather_setup_handler(Some(handle_weather_setup));
    widgets::set_timer_done_handler(Some(handle_timer_done));
    widgets::set_photo_pick_handler(Some(handle_photo_pick));
    widgets::set_normal_context_handler(Some(handle_normal_context));
    widgets::set_lyrics_import_handler(Some(handle_lyrics_import));
}

/// Synchronizes the Luna desktop widget layer with the active profile (or edit-mode draft).
pub(crate) fn sync(desktop_hwnd: HWND) {
    if !crate::desk() || desktop_hwnd.is_null() { return; }
    DESKTOP_HWND.store(desktop_hwnd as isize, Relaxed);
    install_handlers();
    let edit_ov = editor::overlay();
    let profile = editor::draft_profile().unwrap_or_else(luna::load);
    scenes::sync(desktop_hwnd, &profile.profile_id, profile.enabled);
    widgets::sync(desktop_hwnd, &profile, edit_ov.as_ref());
}

/// Repositions all Luna desktop widgets after display resolution or DPI changes.
pub(crate) fn reposition(desktop_hwnd: HWND) {
    if !crate::desk() || desktop_hwnd.is_null() { return; }
    scenes::reposition(desktop_hwnd);
    widgets::reposition(desktop_hwnd);
    if editor::is_active() {
        editor::topbar::refresh();
    }
}

/// Handles broadcast Luna IPC commands (`CMD_RELOAD`, `CMD_EDIT_ENTER`, `CMD_GALLERY_OPEN`, `CMD_MEDIA_CHANGED`).
pub(crate) fn on_ipc(desktop_hwnd: HWND, cmd: usize) {
    if !crate::desk() || desktop_hwnd.is_null() { return; }
    DESKTOP_HWND.store(desktop_hwnd as isize, Relaxed);
    match cmd {
        CMD_RELOAD => {
            luna::reload();
            widgets::reload_weather();
            widgets::refresh_photos();
            sync(desktop_hwnd);
        }
        CMD_SCENE_RELOAD => {
            let p = editor::draft_profile().unwrap_or_else(luna::load);
            scenes::on_scene_reload(desktop_hwnd, &p.profile_id, p.enabled);
        }
        CMD_EDIT_ENTER => {
            if luna::enabled() {
                editor::enter_edit(desktop_hwnd);
            }
        }
        CMD_GALLERY_OPEN => {
            if luna::enabled() {
                editor::open_gallery(desktop_hwnd);
            }
        }
        CMD_MEDIA_CHANGED => widgets::reload_media(),
        _ => {}
    }
}

/// Destroys active edit UI and widget windows on desktop teardown.
pub(crate) fn on_destroy() {
    if !crate::desk() { return; }
    DESKTOP_HWND.store(0, Relaxed);
    editor::on_destroy();
    scenes::on_destroy();
    widgets::on_destroy();
}

/// Returns `true` when a non-shell foreground window covers `mon` within 2px tolerance.
#[cfg(test)]
pub(crate) fn is_fullscreen_cover(fg_class: &str, fg_rect: [i32; 4], mon: [i32; 4]) -> bool {
    widgets::is_fullscreen_cover(fg_class, fg_rect, mon)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: [i32; 4] = [0, 0, 1920, 1080];

    #[test]
    fn fullscreen_cover_detects_borderless_and_tolerance() {
        assert!(is_fullscreen_cover("ApplicationFrameWindow", [0, 0, 1920, 1080], MON));
        assert!(is_fullscreen_cover("SDL_app", [2, 2, 1918, 1078], MON));
        assert!(is_fullscreen_cover("UnrealWindow", [-1, -1, 1921, 1081], MON));
        assert!(!is_fullscreen_cover("SDL_app", [3, 0, 1920, 1080], MON));
    }

    #[test]
    fn fullscreen_cover_ignores_maximized_with_taskbar_and_secondary_monitor() {
        assert!(!is_fullscreen_cover("Chrome_WidgetWin_1", [0, 0, 1920, 1032], MON));
        assert!(!is_fullscreen_cover("CabinetWClass", [-8, -8, 1928, 1040], MON));
        assert!(!is_fullscreen_cover("GameWindow", [1920, 0, 3840, 1080], MON));
        assert!(!is_fullscreen_cover("GameWindow", [-1920, 0, 0, 1080], MON));
        assert!(is_fullscreen_cover("GameWindow", [0, 0, 3840, 1080], MON));
    }

    #[test]
    fn fullscreen_cover_excludes_shell_and_luna_classes() {
        for cls in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_luna_status", "RxLunaClock", "progman", ""] {
            assert!(!is_fullscreen_cover(cls, MON, MON), "class={cls}");
        }
        assert!(!is_fullscreen_cover("GameWindow", MON, [0, 0, 0, 1080]));
    }
}
