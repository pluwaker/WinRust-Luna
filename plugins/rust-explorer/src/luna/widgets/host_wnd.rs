//! Fullscreen cover check, class registration, monitor lookup, and `RxLunaWidget` wndproc.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::luna::WidgetKind;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{BeginPaint, ClientToScreen, EndPaint, GetMonitorInfoW, HDC, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{GetCapture, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_SHIFT},
        WindowsAndMessaging::*,
    },
};

use super::{
    host::{CLASS_NAME, EditEvent, HOST, HOST_TIMER_ID, HWND_BOTTOM, lower_above_desktop, on_tick},
    host_input, host_notes,
    host_paint::{find_info, handle_hit, on_mouse_wheel, paint_widget},
    host_tip,
};

const FS_TOLERANCE_PX: i32 = 2;
const EXCLUDED_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_luna_status", "RxLunaClock", CLASS_NAME];

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_fullscreen_cover(fg_class: &str, fg_rect: [i32; 4], mon: [i32; 4]) -> bool {
    if mon[2] <= mon[0] || mon[3] <= mon[1] || fg_class.is_empty() { return false; }
    if EXCLUDED_CLASSES.iter().any(|c| fg_class.eq_ignore_ascii_case(c)) { return false; }
    fg_rect[0] <= mon[0] + FS_TOLERANCE_PX && fg_rect[1] <= mon[1] + FS_TOLERANCE_PX
        && fg_rect[2] >= mon[2] - FS_TOLERANCE_PX && fg_rect[3] >= mon[3] - FS_TOLERANCE_PX
}

pub(crate) unsafe fn foreground_covers(mon: [i32; 4]) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 { return false; }
    let mut cls_buf = [0u16; 128];
    let n = GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    if n <= 0 { return false; }
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r) == 0 { return false; }
    is_fullscreen_cover(&String::from_utf16_lossy(&cls_buf[..n as usize]), [r.left, r.top, r.right, r.bottom], mon)
}

pub(crate) fn primary_monitor() -> ([i32; 4], u32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let rect = if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
            [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom]
        } else {
            [0, 0, GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)]
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if !mon.is_null() && GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx != 0 { dx } else { crate::ui::dpi_default().max(96) };
        (rect, dpi)
    }
}

pub(super) unsafe fn register_class() {
    if CLASS_REGISTERED.swap(true, Relaxed) { return; }
    let cls = crate::w(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(widget_proc),
        hInstance: GetModuleHandleW(ptr::null()),
        hCursor: ptr::null_mut(),
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassExW(&wc);
}

unsafe extern "system" fn widget_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            if lp != 0 {
                let pos = &mut *(lp as *mut WINDOWPOS);
                if pos.flags & SWP_NOZORDER == 0 { pos.hwndInsertAfter = HWND_BOTTOM; }
                let is_notes = find_info(h).is_some_and(|(_, k, ..)| k == WidgetKind::Notes);
                if !is_notes { pos.flags |= SWP_NOACTIVATE; }
            }
            0
        }
        WM_MOUSEACTIVATE => {
            let is_notes = find_info(h).is_some_and(|(_, k, ..)| k == WidgetKind::Notes);
            if is_notes { MA_ACTIVATE as LRESULT } else { MA_NOACTIVATE as LRESULT }
        }
        WM_CTLCOLOREDIT => host_notes::handle_ctlcolor_edit(wp as HDC, lp as HWND)
            .map_or_else(|| DefWindowProcW(h, msg, wp, lp), |br| br as LRESULT),
        WM_SETCURSOR => {
            if let Some((id, ..)) = find_info(h) {
                let edit_mode = HOST.with_borrow(|st| st.edit.is_some());
                if host_input::on_set_cursor(h, &id, edit_mode) { return 1; }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_TIMER if wp == HOST_TIMER_ID => { on_tick(); 0 }
        msg if msg == crate::luna::data::media_cover::WM_MEDIA_COVER_READY => {
            if crate::luna::data::media::poll_async() { super::host::repaint_media_widgets(); }
            0
        }
        WM_TIMER if wp == host_input::ANIM_TIMER_ID => {
            if let Some((id, ..)) = find_info(h) {
                if host_input::on_anim_tick(h, &id) { paint_widget(&id); }
            }
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            if let Some((id, ..)) = find_info(h) { paint_widget(&id); }
            0
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
            let (lx, ly) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut pt = POINT { x: lx, y: ly };
            ClientToScreen(h, &mut pt);
            let Some((id, kind, ..)) = find_info(h) else { return 0; };
            if let Some(cb) = HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler)) {
                match msg {
                    WM_LBUTTONDOWN => {
                        SetCapture(h);
                        cb(EditEvent::MouseDown { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] });
                    }
                    WM_MOUSEMOVE => cb(EditEvent::MouseMove { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] }),
                    WM_LBUTTONUP => {
                        cb(EditEvent::MouseUp { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] });
                        if GetCapture() == h { let _ = ReleaseCapture(); }
                    }
                    _ => {}
                }
                return 0;
            }
            match msg {
                WM_MOUSEMOVE => { if host_input::on_mouse_move(h, &id, lx, ly) { paint_widget(&id); } }
                WM_LBUTTONDOWN => {
                    if kind == WidgetKind::Notes { let _ = SetFocus(h); lower_above_desktop(h); }
                    if host_input::on_lbutton_down(h, &id, lx, ly) { paint_widget(&id); }
                }
                WM_LBUTTONUP => {
                    let (act, repaint) = host_input::on_lbutton_up(h, &id, lx, ly);
                    if let Some(a) = act { handle_hit(h, &id, a); }
                    else if repaint { paint_widget(&id); }
                }
                WM_LBUTTONDBLCLK => {
                    if let Some(a) = host_input::on_lbutton_dblclk(&id, lx, ly) { handle_hit(h, &id, a); }
                }
                _ => {}
            }
            0
        }
        WM_MOUSEWHEEL => {
            if let Some((id, ..)) = find_info(h) {
                let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(h, &mut pt);
                if on_mouse_wheel(h, &id, delta, pt.x, pt.y) { paint_widget(&id); }
            }
            0
        }
        WM_CAPTURECHANGED => {
            if lp as HWND != h {
                if let Some(cb) = HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler)) {
                    cb(EditEvent::CaptureLost);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some((id, ..)) = find_info(h) {
                if host_input::on_mouse_leave(h, &id) { paint_widget(&id); }
            }
            0
        }
        WM_RBUTTONUP => {
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ClientToScreen(h, &mut pt);
            if let Some((id, ..)) = find_info(h) {
                if let Some(cb) = HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler)) {
                    cb(EditEvent::RightClick { id, screen_pt: [pt.x, pt.y] });
                } else if let Some(cb) = HOST.with_borrow(|st| st.normal_context) {
                    cb(h, &id, [pt.x, pt.y]);
                }
            }
            0
        }
        WM_KEYDOWN => {
            if let (Some((id, ..)), Some(cb)) = (find_info(h), HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler))) {
                cb(EditEvent::KeyDown { id, vk: wp as u32, ctrl: GetKeyState(VK_CONTROL as i32) < 0, shift: GetKeyState(VK_SHIFT as i32) < 0 });
                return 0;
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_NCDESTROY => {
            if let Some((id, ..)) = find_info(h) { host_input::remove_widget(h, &id); }
            host_notes::close_for_parent(h, true);
            host_tip::destroy_for_parent(h);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
