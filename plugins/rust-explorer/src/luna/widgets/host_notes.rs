//! Owned `WS_POPUP | ES_AUTOHSCROLL` native `EDIT` editor (`RxLunaNoteEdit`) for Notes quick-add and inline editing.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr};
use winrust_common::luna::{layout::dip_to_px, tokens};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Gdi::{CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, ClientToScreen, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, FF_DONTCARE, GetDC, HBRUSH, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, ReleaseDC, SetBkColor, SetTextColor, SetWindowRgn},
        GdiPlus::*,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::{EM_SETMARGINS, EM_SETSEL}, Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE, VK_RETURN}, WindowsAndMessaging::*},
};
use super::{host, state::STATE, surface::Palette};

const WM_EDIT_KILL: u32 = WM_APP + 41;
const EC_LEFTMARGIN: usize = 0x1;
const EC_RIGHTMARGIN: usize = 0x2;
const PROP_OLD_PROC: &str = "RxLunaNoteEditOldProc";
const FIELD_RADIUS_DIP: i32 = 8;
const FIELD_PAD_DIP: i32 = 8;
pub(crate) const EDIT_BG_RGB: u32 = 0x26272E;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteEditTarget { QuickAdd, Item(u64) }

struct ActiveNoteEdit {
    parent: HWND, edit: HWND, font: HFONT, bg: HBRUSH, old_proc: isize,
    widget_id: String, content_id: String, target: NoteEditTarget,
    accent: u32, dpi: u32, initial_text: String,
}

thread_local! { static ACTIVE: RefCell<Option<ActiveNoteEdit>> = const { RefCell::new(None) }; }

unsafe fn read_text(edit: HWND) -> String {
    let len = GetWindowTextLengthW(edit).max(0) as usize;
    if len == 0 { return String::new(); }
    let mut buf = vec![0u16; len + 1];
    let got = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&buf[..got.min(len)])
}

pub(crate) fn active_target(widget_id: &str) -> Option<NoteEditTarget> {
    ACTIVE.with_borrow(|a| a.as_ref().filter(|e| e.widget_id == widget_id).map(|e| e.target))
}

unsafe fn paint_focus_ring(h: HWND) {
    let Some((accent, dpi)) = ACTIVE.with_borrow(|a| a.as_ref().filter(|e| e.edit == h).map(|e| (e.accent, e.dpi))) else { return; };
    let mut rc = RECT::default();
    GetClientRect(h, &mut rc);
    let dc = GetDC(h);
    if dc.is_null() { return; }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let pen_w = dip_to_px(2, dpi).max(2) as f32;
        let (ins, w, h_px) = (pen_w * 0.5, (rc.right - rc.left) as f32 - pen_w, (rc.bottom - rc.top) as f32 - pen_w);
        let mut path: *mut GpPath = ptr::null_mut();
        if w > 1.0 && h_px > 1.0 && GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            super::surface::add_round_rect(path, ins, ins, w, h_px, dip_to_px(FIELD_RADIUS_DIP, dpi) as f32);
            let mut pen: *mut GpPen = ptr::null_mut();
            if GdipCreatePen1(tokens::argb(accent, 255), pen_w, UnitPixel, &mut pen) == 0 && !pen.is_null() {
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
    }
    ReleaseDC(h, dc);
}

unsafe extern "system" fn note_edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let old = GetPropW(h, crate::w(PROP_OLD_PROC).as_ptr()) as isize;
    match msg {
        WM_KEYDOWN if wp as u16 == VK_RETURN => { close_edit(true); return 0; }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => { close_edit(false); return 0; }
        WM_CHAR if wp == '\r' as usize || wp == '\n' as usize => return 0,
        WM_KILLFOCUS => { let _ = PostMessageW(h, WM_EDIT_KILL, 0, 0); return 0; }
        WM_EDIT_KILL => { if GetFocus() != h { close_edit(true); } return 0; }
        WM_PAINT => {
            if old != 0 { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, msg, wp, lp); }
            paint_focus_ring(h);
            return 0;
        }
        _ => {}
    }
    if old != 0 { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, msg, wp, lp) } else { DefWindowProcW(h, msg, wp, lp) }
}

/// Opens the owned popup native `EDIT` over `rect_client` for either quick-add or inline item editing.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn open_edit(
    parent: HWND, widget_id: &str, content_id: &str, profile_id: &str,
    target: NoteEditTarget, rect_client: RECT, initial_text: &str, dpi: u32,
) {
    if parent.is_null() || IsWindow(parent) == 0 { return; }
    if let Some(edit) = ACTIVE.with_borrow(|a| a.as_ref().filter(|e| e.parent == parent && e.target == target && IsWindow(e.edit) != 0).map(|e| e.edit)) {
        let _ = SetFocus(edit);
        return;
    }
    close_edit(true);

    let (wd, ht) = ((rect_client.right - rect_client.left).max(24), (rect_client.bottom - rect_client.top).max(20));
    let mut origin = POINT { x: rect_client.left, y: rect_client.top };
    ClientToScreen(parent, &mut origin);
    let edit = CreateWindowExW(
        WS_EX_TOOLWINDOW, crate::w("EDIT").as_ptr(), crate::w(initial_text).as_ptr(),
        WS_POPUP | ES_AUTOHSCROLL as u32, origin.x, origin.y, wd, ht,
        parent, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null(),
    );
    if edit.is_null() { return; }

    let px = dip_to_px(12, dpi).max(10);
    let face = winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string());
    let font = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32, crate::w(&face).as_ptr());
    if !font.is_null() { SendMessageW(edit, WM_SETFONT, font as WPARAM, 1); }
    let bg = CreateSolidBrush(tokens::colorref(EDIT_BG_RGB));
    let pad = dip_to_px(FIELD_PAD_DIP, dpi);
    SendMessageW(edit, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, ((pad as isize) << 16) | (pad as isize & 0xFFFF));

    let d = dip_to_px(FIELD_RADIUS_DIP * 2, dpi);
    let rgn = CreateRoundRectRgn(0, 0, wd + 1, ht + 1, d, d);
    if !rgn.is_null() && SetWindowRgn(edit, rgn, 1) == 0 { DeleteObject(rgn as HGDIOBJ); }

    let old_proc = SetWindowLongPtrW(edit, GWLP_WNDPROC, note_edit_proc as *const () as isize);
    SetPropW(edit, crate::w(PROP_OLD_PROC).as_ptr(), old_proc as *mut _);
    let pal = Palette::from_profile(profile_id);
    ACTIVE.with_borrow_mut(|a| {
        *a = Some(ActiveNoteEdit {
            parent, edit, font, bg, old_proc, widget_id: widget_id.to_string(),
            content_id: content_id.to_string(), target, accent: pal.accent, dpi,
            initial_text: initial_text.to_string(),
        });
    });

    if matches!(target, NoteEditTarget::Item(_)) { SendMessageW(edit, EM_SETSEL, 0, -1); }
    else { let len = initial_text.encode_utf16().count() as isize; SendMessageW(edit, EM_SETSEL, len as usize, len); }
    ShowWindow(edit, SW_SHOW);
    let _ = SetFocus(edit);
    super::host_paint::paint_widget(widget_id);
}

/// Closes the active popup editor, optionally committing changes and flushing Notes to disk immediately.
pub(super) unsafe fn close_edit(commit: bool) {
    let Some(entry) = ACTIVE.with_borrow_mut(|a| a.take()) else { return; };
    let text = if !entry.edit.is_null() && IsWindow(entry.edit) != 0 {
        let t = read_text(entry.edit);
        if entry.old_proc != 0 { SetWindowLongPtrW(entry.edit, GWLP_WNDPROC, entry.old_proc); }
        RemovePropW(entry.edit, crate::w(PROP_OLD_PROC).as_ptr());
        let _ = DestroyWindow(entry.edit);
        t
    } else { String::new() };
    if !entry.font.is_null() { DeleteObject(entry.font as HGDIOBJ); }
    if !entry.bg.is_null() { DeleteObject(entry.bg as HGDIOBJ); }

    if commit {
        let trimmed = text.trim();
        let mutated = match entry.target {
            NoteEditTarget::QuickAdd => {
                if !trimmed.is_empty() {
                    if let Some(rem) = winrust_common::luna::island_state::parse_reminder_phrase(trimmed, super::super::data::weather::now_utc_ms()) {
                        let mut rems = winrust_common::luna::island_state::load_reminders();
                        rems.push(rem);
                        let _ = winrust_common::luna::island_state::save_reminders(&rems);
                    }
                    STATE.with_borrow_mut(|s| s.add_note(&entry.content_id, trimmed))
                } else {
                    false
                }
            }
            NoteEditTarget::Item(item_id) => !trimmed.is_empty() && trimmed != entry.initial_text.trim() && STATE.with_borrow_mut(|s| s.edit_note(&entry.content_id, item_id, trimmed)),
        };
        if mutated {
            let key = if entry.content_id.is_empty() { "notes-main" } else { entry.content_id.as_str() };
            STATE.with_borrow_mut(|s| { s.flush_due_notes(Some(key)); });
        }
    }
    if !entry.parent.is_null() && IsWindow(entry.parent) != 0 {
        host::lower_above_desktop(entry.parent);
        super::host_paint::paint_widget(&entry.widget_id);
    }
}

pub(super) unsafe fn close_for_parent(parent: HWND, commit: bool) {
    if ACTIVE.with_borrow(|a| a.as_ref().is_some_and(|e| e.parent == parent)) { close_edit(commit); }
}

pub(super) unsafe fn handle_ctlcolor_edit(dc: HDC, edit: HWND) -> Option<HBRUSH> {
    let bg = ACTIVE.with_borrow(|a| a.as_ref().filter(|e| e.edit == edit).map(|e| e.bg))?;
    SetTextColor(dc, tokens::colorref(tokens::FG));
    SetBkColor(dc, tokens::colorref(EDIT_BG_RGB));
    Some(bg)
}

/// Clicking the `+` button commits active QuickAdd text or opens QuickAdd if not yet focused.
pub(super) unsafe fn on_add_button(parent: HWND, widget_id: &str, content_id: &str, profile_id: &str, input_rect: RECT, dpi: u32) {
    if ACTIVE.with_borrow(|a| a.as_ref().is_some_and(|e| e.widget_id == widget_id && e.target == NoteEditTarget::QuickAdd)) {
        close_edit(true);
    } else {
        open_edit(parent, widget_id, content_id, profile_id, NoteEditTarget::QuickAdd, input_rect, "", dpi);
    }
}
