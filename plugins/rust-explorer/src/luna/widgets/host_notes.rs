//! Inline Win32 `EDIT` child window for `Notes` quick-add (preserves caret/focus across sibling ticks)
//! and tooltip helper for `CpuMemory` GiB details (B07, B11).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, mem::size_of, ptr};
use winrust_common::luna::tokens;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{COLOR_WINDOW, CreateSolidBrush, DeleteObject, HBRUSH, HFONT, HGDIOBJ, SetBkColor, SetTextColor, CreateFontW, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, FF_DONTCARE},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW, TTTOOLINFOW},
        Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            CallWindowProcW, CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL, GWLP_WNDPROC, GetWindowTextLengthW,
            GetWindowTextW, IsWindow, MoveWindow, SW_HIDE, SW_SHOW, SendMessageW, SetWindowLongPtrW, SetWindowTextW,
            ShowWindow, WM_CHAR, WM_KEYDOWN, WM_SETFONT, WNDPROC, WS_CHILD, WS_VISIBLE,
        },
    },
};

struct NoteEditEntry {
    parent: HWND,
    edit: HWND,
    font: HFONT,
    bg: HBRUSH,
    orig_proc: WNDPROC,
    content_id: String,
    widget_id: String,
    last_rect: RECT,
}

thread_local! {
    static EDITS: RefCell<HashMap<isize, NoteEditEntry>> = RefCell::new(HashMap::new());
    static TIPS: RefCell<HashMap<isize, (HWND, String)>> = RefCell::new(HashMap::new());
}

unsafe fn read_text(edit: HWND) -> String {
    let len = GetWindowTextLengthW(edit).max(0) as usize;
    if len == 0 { return String::new(); }
    let mut buf = vec![0u16; len + 1];
    let got = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&buf[..got.min(len)])
}

unsafe extern "system" fn edit_subclass_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let key = h as isize;
    let info = EDITS.with_borrow(|m| m.get(&key).map(|e| (e.orig_proc, e.content_id.clone(), e.widget_id.clone())));
    let Some((orig, content_id, widget_id)) = info else { return 0; };
    if msg == WM_KEYDOWN {
        if wp as u16 == VK_RETURN {
            let txt = read_text(h);
            if !txt.trim().is_empty() {
                SetWindowTextW(h, crate::w("").as_ptr());
                super::host_wnd::on_note_quick_add(&widget_id, &content_id, txt);
            }
            return 0;
        }
        if wp as u16 == VK_ESCAPE {
            SetWindowTextW(h, crate::w("").as_ptr());
            return 0;
        }
    }
    if msg == WM_CHAR && (wp == '\r' as usize || wp == '\n' as usize) {
        return 0;
    }
    CallWindowProcW(orig, h, msg, wp, lp)
}

/// Ensures the inline `EDIT` child exists on `parent` at `r` without disturbing caret or focus when unchanged.
pub(super) unsafe fn sync_note_edit(parent: HWND, widget_id: &str, content_id: &str, r: RECT, dpi: u32, visible: bool) {
    let pad = winrust_common::luna::layout::dip_to_px(8, dpi);
    let inner = RECT { left: r.left + pad, top: r.top + 3, right: (r.right - pad).max(r.left + pad + 1), bottom: (r.bottom - 3).max(r.top + 4) };
    let existing = EDITS.with_borrow(|m| m.iter().find(|(_, e)| e.parent == parent).map(|(&k, e)| (k, e.edit, e.last_rect)));
    if let Some((key, edit, prev_r)) = existing {
        if !visible {
            ShowWindow(edit, SW_HIDE);
            return;
        }
        if prev_r.left != inner.left || prev_r.top != inner.top || prev_r.right != inner.right || prev_r.bottom != inner.bottom {
            MoveWindow(edit, inner.left, inner.top, inner.right - inner.left, inner.bottom - inner.top, 1);
            EDITS.with_borrow_mut(|m| if let Some(e) = m.get_mut(&key) { e.last_rect = inner; });
        }
        ShowWindow(edit, SW_SHOW);
        return;
    }
    if !visible { return; }
    let inst = GetModuleHandleW(ptr::null());
    let edit = CreateWindowExW(
        0, crate::w("EDIT").as_ptr(), ptr::null(),
        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
        inner.left, inner.top, (inner.right - inner.left).max(1), (inner.bottom - inner.top).max(1),
        parent, 1 as _, inst, ptr::null(),
    );
    if edit.is_null() { return; }
    let px = winrust_common::luna::layout::dip_to_px(12, dpi).max(10);
    let face = winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string());
    let font = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32, crate::w(&face).as_ptr());
    SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
    let bg = CreateSolidBrush(tokens::colorref(tokens::CARD_BG));
    let orig_raw = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as isize);
    let orig_proc: WNDPROC = if orig_raw != 0 { Some(std::mem::transmute(orig_raw)) } else { None };
    let key = edit as isize;
    EDITS.with_borrow_mut(|m| {
        m.insert(key, NoteEditEntry { parent, edit, font, bg, orig_proc, content_id: content_id.to_string(), widget_id: widget_id.to_string(), last_rect: inner });
    });
}

pub(super) unsafe fn focus_note_edit(parent: HWND) {
    let edit = EDITS.with_borrow(|m| m.values().find(|e| e.parent == parent).map(|e| e.edit));
    if let Some(h) = edit {
        if IsWindow(h) != 0 { let _ = SetFocus(h); }
    }
}

pub(super) unsafe fn handle_ctlcolor_edit(dc: windows_sys::Win32::Graphics::Gdi::HDC, edit: HWND) -> Option<HBRUSH> {
    let bg = EDITS.with_borrow(|m| m.get(&(edit as isize)).map(|e| e.bg))?;
    SetTextColor(dc, tokens::colorref(tokens::FG));
    SetBkColor(dc, tokens::colorref(tokens::CARD_BG));
    let _ = COLOR_WINDOW;
    Some(bg)
}

pub(super) unsafe fn destroy_for_parent(parent: HWND) {
    let removed: Vec<NoteEditEntry> = EDITS.with_borrow_mut(|m| {
        let keys: Vec<isize> = m.iter().filter(|(_, e)| e.parent == parent).map(|(&k, _)| k).collect();
        keys.into_iter().filter_map(|k| m.remove(&k)).collect()
    });
    for e in removed {
        if !e.edit.is_null() && IsWindow(e.edit) != 0 { let _ = DestroyWindow(e.edit); }
        if !e.font.is_null() { DeleteObject(e.font as HGDIOBJ); }
        if !e.bg.is_null() { DeleteObject(e.bg as HGDIOBJ); }
    }
    if let Some((tip, _)) = TIPS.with_borrow_mut(|m| m.remove(&(parent as isize))) {
        if !tip.is_null() && IsWindow(tip) != 0 { let _ = DestroyWindow(tip); }
    }
}

/// Updates or creates a lightweight Win32 tooltip bound to `parent` (used for `CpuMemory` GiB readout).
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
