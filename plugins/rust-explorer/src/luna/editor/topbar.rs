//! Floating edit-mode top-center bar (`RxLunaEditBar`, `top = 12 DIP`, horizontally centered).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::tokens, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Gdi::ScreenToClient, GdiPlus::StringAlignmentCenter},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IsWindow, SWP_NOACTIVATE,
            SWP_SHOWWINDOW, SetWindowPos, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY,
            WM_SETCURSOR, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
};

use super::{session, ui_util};

const CLASS_NAME: &str = "RxLunaEditBar";
const BAR_H_DIP: i32 = 46;
const BAR_TOP_DIP: i32 = 12;
const BAR_MIN_W_DIP: i32 = 520;
const BAR_MAX_W_DIP: i32 = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Btn {
    None,
    Add,
    Cancel,
    Done,
}

struct BarState {
    hwnd: HWND,
    dpi: u32,
    w: i32,
    h: i32,
    hover: Btn,
    pressed: Btn,
    btn_add: RECT,
    btn_cancel: RECT,
    btn_done: RECT,
}

thread_local! {
    static BAR: RefCell<Option<BarState>> = const { RefCell::new(None) };
}
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn layout_buttons(w: i32, h: i32, dpi: u32) -> (RECT, RECT, RECT, RECT) {
    let sc = |d| ui_util::sc(d, dpi);
    let pad = sc(8);
    let bh = (h - pad * 2).max(sc(26));
    let y0 = (h - bh) / 2;
    let gap = sc(6);
    let done_w = sc(86);
    let cancel_w = sc(84);
    let add_w = sc(102);

    let done = RECT { left: w - pad - done_w, top: y0, right: w - pad, bottom: y0 + bh };
    let cancel = RECT { left: done.left - gap - cancel_w, top: y0, right: done.left - gap, bottom: y0 + bh };
    let add = RECT { left: pad, top: y0, right: pad + add_w, bottom: y0 + bh };
    let status = RECT { left: add.right + sc(10), top: y0, right: (cancel.left - sc(10)).max(add.right + sc(10)), bottom: y0 + bh };
    (add, status, cancel, done)
}

unsafe fn paint(st: &mut BarState) {
    let (add, status_r, cancel, done) = layout_buttons(st.w, st.h, st.dpi);
    st.btn_add = add;
    st.btn_cancel = cancel;
    st.btn_done = done;
    let dirty = session::is_dirty();
    let err = session::last_error();
    let face = ui_util::ui_face();
    let dpi = st.dpi;
    let (w, h) = (st.w, st.h);
    let hover = st.hover;
    let pressed = st.pressed;

    ui_util::with_layered_surface(st.hwnd, w, h, |g, _| {
        let stroke = ui_util::sc(1, dpi).max(1) as f32;
        let rad = (h as f32) * 0.5;
        ui_util::fill_round_rect(
            g, stroke * 0.5, stroke * 0.5, w as f32 - stroke, h as f32 - stroke, rad,
            ui_util::panel_bg(242), ui_util::rim_col(56), stroke,
        );
        let br = ui_util::sc(14, dpi) as f32;
        let px = ui_util::sc(13, dpi) as f32;

        let add_bg = if pressed == Btn::Add { tokens::argb(0xFFFFFF, 62) } else if hover == Btn::Add { tokens::argb(0xFFFFFF, 44) } else { tokens::argb(0xFFFFFF, 22) };
        ui_util::fill_round_rect(g, add.left as f32, add.top as f32, (add.right - add.left) as f32, (add.bottom - add.top) as f32, br, add_bg, ui_util::rim_col(32), stroke);
        ui_util::draw_text_gp(g, t!("+ Виджет", "+ Widget", tw: "+ 微件"), add, &face, px, true, tokens::argb(tokens::FG, 255), StringAlignmentCenter);

        let (status_txt, status_col) = if let Some(ref e) = err {
            (e.as_str(), tokens::argb(tokens::TODAY, 255))
        } else if dirty {
            (t!("Есть несохранённые изменения", "Unsaved changes", tw: "有未儲存的變更"), tokens::argb(tokens::ACCENT, 255))
        } else {
            (t!("Правка виджетов · перетаскивайте", "Edit widgets · drag to move", tw: "編輯微件 · 拖曳移動"), tokens::argb(tokens::MUTED, 235))
        };
        ui_util::draw_text_gp(g, status_txt, status_r, &face, ui_util::sc(12, dpi) as f32, err.is_some(), status_col, StringAlignmentCenter);

        let cancel_bg = if pressed == Btn::Cancel { tokens::argb(0xFFFFFF, 56) } else if hover == Btn::Cancel { tokens::argb(0xFFFFFF, 38) } else { tokens::argb(0xFFFFFF, 16) };
        ui_util::fill_round_rect(g, cancel.left as f32, cancel.top as f32, (cancel.right - cancel.left) as f32, (cancel.bottom - cancel.top) as f32, br, cancel_bg, 0, 0.0);
        ui_util::draw_text_gp(g, t!("Отмена", "Cancel", tw: "取消"), cancel, &face, px, false, tokens::argb(tokens::FG, 240), StringAlignmentCenter);

        let done_alpha = if pressed == Btn::Done { 195 } else if hover == Btn::Done { 230 } else { 255 };
        ui_util::fill_round_rect(g, done.left as f32, done.top as f32, (done.right - done.left) as f32, (done.bottom - done.top) as f32, br, tokens::argb(tokens::ACCENT, done_alpha), 0, 0.0);
        ui_util::draw_text_gp(g, t!("Готово", "Done", tw: "完成"), done, &face, px, true, tokens::argb(tokens::ON_ACCENT, 255), StringAlignmentCenter);
    });
}

fn hit_btn(st: &BarState, x: i32, y: i32) -> Btn {
    if ui_util::pt_in(st.btn_add, x, y) { Btn::Add }
    else if ui_util::pt_in(st.btn_cancel, x, y) { Btn::Cancel }
    else if ui_util::pt_in(st.btn_done, x, y) { Btn::Done }
    else { Btn::None }
}

unsafe extern "system" fn bar_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let hand = BAR.with_borrow(|slot| slot.as_ref().is_some_and(|st| hit_btn(st, pt.x, pt.y) != Btn::None));
            ui_util::set_cursor_hand(hand);
            1
        }
        WM_MOUSEMOVE => {
            ui_util::track_leave(h);
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut repaint = false;
            BAR.with_borrow_mut(|slot| {
                if let Some(st) = slot.as_mut() {
                    let b = hit_btn(st, x, y);
                    if b != st.hover { st.hover = b; repaint = true; }
                }
            });
            if repaint { refresh(); }
            0
        }
        ui_util::WM_MOUSELEAVE => {
            let repaint = BAR.with_borrow_mut(|slot| slot.as_mut().is_some_and(|st| {
                let c = st.hover != Btn::None || st.pressed != Btn::None;
                st.hover = Btn::None; st.pressed = Btn::None; c
            }));
            if repaint { refresh(); }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let btn = BAR.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let b = hit_btn(st, x, y);
                st.pressed = b; st.hover = b;
                Some(b)
            }).unwrap_or(Btn::None);
            if btn != Btn::None { SetCapture(h); refresh(); }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let (had_press, fire) = BAR.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return (false, None); };
                let p = std::mem::replace(&mut st.pressed, Btn::None);
                let now = hit_btn(st, x, y);
                st.hover = now;
                (p != Btn::None, (p != Btn::None && p == now).then_some(p))
            });
            if had_press { ReleaseCapture(); }
            refresh();
            let desk = session::desktop_hwnd();
            match fire {
                Some(Btn::Add) => session::open_gallery(desk),
                Some(Btn::Cancel) => session::exit_edit(desk, false),
                Some(Btn::Done) => session::exit_edit(desk, true),
                _ => {}
            }
            0
        }
        WM_NCDESTROY => {
            BAR.with_borrow_mut(|slot| { if slot.as_ref().is_some_and(|st| st.hwnd == h) { *slot = None; } });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn show(owner: HWND) {
    let (mon, dpi) = ui_util::primary_monitor();
    let target_w_dip = if session::last_error().is_some() { BAR_MAX_W_DIP } else { BAR_MIN_W_DIP };
    let w = ui_util::sc(target_w_dip, dpi).min((mon[2] - mon[0] - ui_util::sc(32, dpi)).max(240));
    let h_px = ui_util::sc(BAR_H_DIP, dpi);
    let x = mon[0] + (mon[2] - mon[0] - w) / 2;
    let y = mon[1] + ui_util::sc(BAR_TOP_DIP, dpi);

    let exists = BAR.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 }));
    if exists {
        BAR.with_borrow_mut(|slot| {
            if let Some(st) = slot.as_mut() {
                st.w = w; st.h = h_px; st.dpi = dpi;
                unsafe {
                    let _ = SetWindowPos(st.hwnd, ptr::null_mut(), x, y, w, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    paint(st);
                }
            }
        });
        return;
    }

    unsafe {
        if !REGISTERED.swap(true, Relaxed) {
            ui_util::register_class(CLASS_NAME, Some(bar_proc), ptr::null_mut());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            crate::w(CLASS_NAME).as_ptr(),
            ptr::null(),
            WS_POPUP,
            x, y, w, h_px,
            owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null(),
        );
        if hwnd.is_null() { return; }
        let mut st = BarState { hwnd, dpi, w, h: h_px, hover: Btn::None, pressed: Btn::None, btn_add: RECT::default(), btn_cancel: RECT::default(), btn_done: RECT::default() };
        paint(&mut st);
        let _ = SetWindowPos(hwnd, ptr::null_mut(), x, y, w, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        BAR.with_borrow_mut(|slot| *slot = Some(st));
    }
}

pub(crate) fn refresh() {
    let has = BAR.with_borrow(|s| s.is_some());
    if !has { return; }
    let desk = session::desktop_hwnd();
    show(desk);
}

pub(crate) fn close() {
    let prev = BAR.with_borrow_mut(|slot| slot.take());
    if let Some(st) = prev {
        if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } {
            unsafe { let _ = DestroyWindow(st.hwnd); }
        }
    }
}
