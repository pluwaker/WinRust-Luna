//! Luna M1 desktop clock card (`RxLunaClock`): single layered `HWND_BOTTOM` widget active only in `--desktop` mode.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, mem::size_of, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::luna::{self, layout};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, SYSTEMTIME, WPARAM},
    Graphics::Gdi::{BeginPaint, EndPaint, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT},
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDNEXT, GW_OWNER, GetSystemMetrics, GetWindow,
            IsWindow, KillTimer, MA_NOACTIVATE, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, WINDOWPOS,
            WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT, WM_TIMER, WM_WINDOWPOSCHANGING, WNDCLASSEXW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

mod draw;

const CLASS_NAME: &str = "RxLunaClock";
const TIMER_ID: usize = 1;

struct CardState {
    hwnd: HWND,
    rect: [i32; 4],
    dpi: u32,
    last_key: Option<draw::ClockKey>,
}

thread_local! {
    static CARD: RefCell<Option<CardState>> = const { RefCell::new(None) };
}
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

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

const HWND_BOTTOM: HWND = 1 as HWND;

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
            paint_if_dirty(false);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            if !dc.is_null() { paint_if_dirty(true); }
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
    if let Some(hwnd) = existing {
        reposition(desktop_hwnd);
        unsafe {
            paint_if_dirty(true);
            lower_card(hwnd);
        }
        return;
    }
    unsafe {
        destroy_card();
        register_class();
        let (mon, dpi) = primary_monitor();
        let rect = layout::clock_card_rect(mon, dpi);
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
        CARD.with_borrow_mut(|slot| {
            *slot = Some(CardState { hwnd, rect, dpi, last_key: None });
        });
        paint_if_dirty(true);
        let _ = SetWindowPos(hwnd, HWND_BOTTOM, rect[0], rect[1], w, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        lower_card(hwnd);
    }
}

/// Repositions and repaints the clock card after display resolution or DPI changes.
pub(crate) fn reposition(desktop_hwnd: HWND) {
    if !crate::desk() || desktop_hwnd.is_null() { return; }
    let has_card = CARD.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 }));
    if !has_card { return; }
    let (mon, dpi) = primary_monitor();
    let rect = layout::clock_card_rect(mon, dpi);
    let action = CARD.with_borrow_mut(|slot| {
        let st = slot.as_mut()?;
        let changed = st.rect != rect || st.dpi != dpi;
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
                lower_card(hwnd);
                paint_if_dirty(true);
            } else {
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
