//! Luna desktop clock card (`RxLunaClock`): single layered `HWND_BOTTOM` widget active only in `--desktop` mode.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, mem::size_of, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::luna::{self, layout};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM},
    Graphics::Gdi::{BeginPaint, EndPaint, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT},
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDNEXT, GW_OWNER, GetClassNameW, GetForegroundWindow,
            GetSystemMetrics, GetWindow, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, KillTimer, MA_NOACTIVATE,
            RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, WINDOWPOS, WM_MOUSEACTIVATE,
            WM_NCDESTROY, WM_PAINT, WM_TIMER, WM_WINDOWPOSCHANGING, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

mod draw;
pub(crate) mod menu;

const CLASS_NAME: &str = "RxLunaClock";
const TIMER_ID: usize = 1;
const FS_POLL_MS: u32 = 1_500;
const FS_TOLERANCE_PX: i32 = 2;
const HWND_BOTTOM: HWND = 1 as HWND;
const EXCLUDED_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_luna_status", CLASS_NAME];

struct CardState {
    hwnd: HWND,
    mon: [i32; 4],
    rect: [i32; 4],
    dpi: u32,
    last_key: Option<draw::ClockKey>,
    hidden_for_fs: bool,
}

thread_local! {
    static CARD: RefCell<Option<CardState>> = const { RefCell::new(None) };
}
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

/// Returns `true` when a non-shell foreground window covers `mon` within 2px tolerance.
pub(crate) fn is_fullscreen_cover(fg_class: &str, fg_rect: [i32; 4], mon: [i32; 4]) -> bool {
    if mon[2] <= mon[0] || mon[3] <= mon[1] || fg_class.is_empty() { return false; }
    if EXCLUDED_CLASSES.iter().any(|c| fg_class.eq_ignore_ascii_case(c)) { return false; }
    fg_rect[0] <= mon[0] + FS_TOLERANCE_PX && fg_rect[1] <= mon[1] + FS_TOLERANCE_PX
        && fg_rect[2] >= mon[2] - FS_TOLERANCE_PX && fg_rect[3] >= mon[3] - FS_TOLERANCE_PX
}

fn clamped_card_rect(mon: [i32; 4], dpi: u32) -> [i32; 4] {
    let r = layout::clock_card_rect(mon, dpi);
    let (left, top) = (r[0].clamp(mon[0], mon[2]), r[1].clamp(mon[1], mon[3]));
    [left, top, r[2].clamp(left, mon[2]), r[3].clamp(top, mon[3])]
}

unsafe fn foreground_covers(mon: [i32; 4]) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 { return false; }
    let mut cls_buf = [0u16; 128];
    let n = GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    if n <= 0 { return false; }
    let fg_class = String::from_utf16_lossy(&cls_buf[..n as usize]);
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r) == 0 { return false; }
    is_fullscreen_cover(&fg_class, [r.left, r.top, r.right, r.bottom], mon)
}

fn primary_monitor() -> ([i32; 4], u32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let rect = if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
            let r = mi.rcMonitor;
            [r.left, r.top, r.right, r.bottom]
        } else {
            [0, 0, GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)]
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if !mon.is_null() && GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx != 0 {
            dx
        } else {
            crate::ui::dpi_default().max(96)
        };
        (rect, dpi)
    }
}

/// Keeps the owned clock card just above its desktop owner and below every normal application window.
unsafe fn lower_card(h: HWND) {
    let owner = GetWindow(h, GW_OWNER);
    for _ in 0..2 {
        let _ = SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        if !owner.is_null() && GetWindow(h, GW_HWNDNEXT) == owner { break; }
    }
}

unsafe fn register_class() {
    if CLASS_REGISTERED.swap(true, Relaxed) { return; }
    let cls = crate::w(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(clock_proc),
        hInstance: GetModuleHandleW(ptr::null()),
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassExW(&wc);
}

unsafe fn schedule_next_tick(h: HWND, t: &SYSTEMTIME) {
    let _ = SetTimer(h, TIMER_ID, draw::next_minute_delay_ms(t.wSecond, t.wMilliseconds), None);
}

unsafe fn paint_if_dirty(force: bool) {
    let mut t: SYSTEMTIME = std::mem::zeroed();
    GetLocalTime(&mut t);
    let key = draw::clock_key(&t);
    let target = CARD.with_borrow_mut(|slot| {
        let st = slot.as_mut()?;
        if st.hwnd.is_null() || IsWindow(st.hwnd) == 0 {
            *slot = None;
            return None;
        }
        if st.hidden_for_fs { return None; }
        let dirty = draw::needs_repaint(st.last_key, key, force);
        if dirty { st.last_key = Some(key); }
        let w = (st.rect[2] - st.rect[0]).max(1);
        let h_px = (st.rect[3] - st.rect[1]).max(1);
        Some((st.hwnd, w, h_px, st.dpi, dirty))
    });
    if let Some((hwnd, w, h_px, dpi, dirty)) = target {
        if dirty { draw::paint_card(hwnd, w, h_px, dpi, &t); }
        schedule_next_tick(hwnd, &t);
    }
}

/// Hides the clock card while covered by fullscreen and restores + repaints if minute changed once clear.
unsafe fn update_fullscreen_state(force_repaint: bool) {
    let state = CARD.with_borrow(|slot| {
        let st = slot.as_ref()?;
        if st.hwnd.is_null() || IsWindow(st.hwnd) == 0 { return None; }
        Some((st.hwnd, st.mon, st.hidden_for_fs))
    });
    let Some((hwnd, mon, was_hidden)) = state else { return; };
    if foreground_covers(mon) {
        CARD.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.hidden_for_fs = true; });
        if !was_hidden || IsWindowVisible(hwnd) != 0 { let _ = ShowWindow(hwnd, SW_HIDE); }
        let _ = SetTimer(hwnd, TIMER_ID, FS_POLL_MS, None);
        return;
    }
    if was_hidden {
        CARD.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.hidden_for_fs = false; });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        lower_card(hwnd);
    }
    paint_if_dirty(force_repaint);
}

unsafe fn destroy_card() {
    let prev = CARD.with_borrow_mut(|slot| slot.take());
    if let Some(st) = prev {
        if !st.hwnd.is_null() && IsWindow(st.hwnd) != 0 {
            let _ = KillTimer(st.hwnd, TIMER_ID);
            let _ = DestroyWindow(st.hwnd);
        }
    }
}

unsafe extern "system" fn clock_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_WINDOWPOSCHANGING => {
            if lp != 0 {
                let pos = &mut *(lp as *mut WINDOWPOS);
                if pos.flags & SWP_NOZORDER == 0 { pos.hwndInsertAfter = HWND_BOTTOM; }
                pos.flags |= SWP_NOACTIVATE;
            }
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_TIMER if wp == TIMER_ID => {
            update_fullscreen_state(false);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            if !dc.is_null() { update_fullscreen_state(true); }
            0
        }
        WM_NCDESTROY => {
            CARD.with_borrow_mut(|slot| {
                if slot.as_ref().is_some_and(|st| st.hwnd == h) { *slot = None; }
            });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Ensures the clock card matches Luna profile state: shown in `--desktop` when enabled + `clock_widget`, else destroyed.
pub(crate) fn sync(desktop_hwnd: HWND) {
    if !crate::desk() { return; }
    let profile = luna::load();
    if !profile.enabled || !profile.clock_widget {
        unsafe { destroy_card(); }
        return;
    }
    if desktop_hwnd.is_null() { return; }
    let existing = CARD.with_borrow(|slot| slot.as_ref().map(|st| st.hwnd).filter(|&h| !h.is_null() && unsafe { IsWindow(h) != 0 }));
    if existing.is_some() {
        reposition(desktop_hwnd);
        return;
    }
    unsafe {
        destroy_card();
        register_class();
        let (mon, dpi) = primary_monitor();
        let rect = clamped_card_rect(mon, dpi);
        let (w, h_px) = ((rect[2] - rect[0]).max(1), (rect[3] - rect[1]).max(1));
        let inst = GetModuleHandleW(ptr::null());
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            crate::w(CLASS_NAME).as_ptr(),
            ptr::null(),
            WS_POPUP,
            rect[0], rect[1], w, h_px,
            desktop_hwnd, ptr::null_mut(), inst, ptr::null(),
        );
        if hwnd.is_null() { return; }
        let covered = foreground_covers(mon);
        CARD.with_borrow_mut(|slot| {
            *slot = Some(CardState { hwnd, mon, rect, dpi, last_key: None, hidden_for_fs: covered });
        });
        if covered {
            let _ = SetTimer(hwnd, TIMER_ID, FS_POLL_MS, None);
        } else {
            paint_if_dirty(true);
            let _ = SetWindowPos(hwnd, HWND_BOTTOM, rect[0], rect[1], w, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            lower_card(hwnd);
        }
    }
}

/// Repositions the clock card after display resolution or DPI changes and enforces fullscreen visibility.
pub(crate) fn reposition(desktop_hwnd: HWND) {
    if !crate::desk() || desktop_hwnd.is_null() { return; }
    let has_card = CARD.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 }));
    if !has_card { return; }
    let (mon, dpi) = primary_monitor();
    let rect = clamped_card_rect(mon, dpi);
    let action = CARD.with_borrow_mut(|slot| {
        let st = slot.as_mut()?;
        let changed = st.rect != rect || st.dpi != dpi || st.mon != mon;
        st.mon = mon;
        st.rect = rect;
        st.dpi = dpi;
        if changed { st.last_key = None; }
        Some((st.hwnd, changed))
    });
    if let Some((hwnd, changed)) = action {
        unsafe {
            if changed {
                let (w, h_px) = ((rect[2] - rect[0]).max(1), (rect[3] - rect[1]).max(1));
                let _ = SetWindowPos(hwnd, HWND_BOTTOM, rect[0], rect[1], w, h_px, SWP_NOACTIVATE);
            }
            update_fullscreen_state(changed);
            if CARD.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hidden_for_fs)) {
                lower_card(hwnd);
            }
        }
    }
}

/// Destroys the clock card and stops its timer on desktop teardown.
pub(crate) fn on_destroy() {
    if !crate::desk() { return; }
    unsafe { destroy_card(); }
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
