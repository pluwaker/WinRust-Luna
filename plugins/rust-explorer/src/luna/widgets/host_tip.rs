//! Lightweight Win32 tooltip helper for Luna widgets (used for `CpuMemory` GiB readout).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW, TTTOOLINFOW},
        WindowsAndMessaging::{CreateWindowExW, DestroyWindow, IsWindow, SendMessageW},
    },
};

thread_local! {
    static TIPS: RefCell<HashMap<isize, (HWND, String)>> = RefCell::new(HashMap::new());
}

pub(super) unsafe fn set_tooltip(parent: HWND, text: &str) {
    let key = parent as isize;
    let existing = TIPS.with_borrow(|m| m.get(&key).cloned());
    if let Some((tip, last)) = existing {
        if last == text || IsWindow(tip) == 0 { return; }
        let mut wide = crate::w(text);
        let ti = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            hwnd: parent,
            uId: parent as usize,
            lpszText: wide.as_mut_ptr(),
            ..Default::default()
        };
        SendMessageW(tip, TTM_UPDATETIPTEXTW, 0, (&ti as *const TTTOOLINFOW) as LPARAM);
        TIPS.with_borrow_mut(|m| { m.insert(key, (tip, text.to_string())); });
        return;
    }
    let inst = GetModuleHandleW(ptr::null());
    let tip = CreateWindowExW(0, TOOLTIPS_CLASSW, ptr::null(), 0, 0, 0, 0, 0, parent, ptr::null_mut(), inst, ptr::null());
    if tip.is_null() { return; }
    let mut wide = crate::w(text);
    let ti = TTTOOLINFOW {
        cbSize: size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_SUBCLASS,
        hwnd: parent,
        uId: parent as usize,
        rect: RECT { left: 0, top: 0, right: 2000, bottom: 2000 },
        lpszText: wide.as_mut_ptr(),
        ..Default::default()
    };
    SendMessageW(tip, TTM_ADDTOOLW, 0, (&ti as *const TTTOOLINFOW) as LPARAM);
    TIPS.with_borrow_mut(|m| { m.insert(key, (tip, text.to_string())); });
}

pub(super) unsafe fn destroy_for_parent(parent: HWND) {
    if let Some((tip, _)) = TIPS.with_borrow_mut(|m| m.remove(&(parent as isize))) {
        if !tip.is_null() && IsWindow(tip) != 0 { let _ = DestroyWindow(tip); }
    }
}
