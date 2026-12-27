//! OLE file drop helper & `CF_HDROP` copy-all for the Island Pro Shelf tab.

use super::super::*;
use windows::Win32::Foundation::{POINTL, HWND as W_HWND};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, implement};
use winrust_common::luna::island_state::{self, ShelfItem};

thread_local! {
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

#[implement(IDropTarget)]
struct ShelfDropTarget;

impl ShelfDropTarget {
    fn has_hdrop(data: &IDataObject) -> bool {
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        unsafe { data.QueryGetData(&fmt).is_ok() }
    }
}

impl IDropTarget_Impl for ShelfDropTarget_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _key: MODIFIERKEYS_FLAGS, _pt: &POINTL, eff: *mut DROPEFFECT) -> windows::core::Result<()> {
        let ok = data.as_ref().is_some_and(ShelfDropTarget::has_hdrop);
        unsafe { *eff = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE }; }
        Ok(())
    }
    fn DragOver(&self, _key: MODIFIERKEYS_FLAGS, _pt: &POINTL, eff: *mut DROPEFFECT) -> windows::core::Result<()> {
        unsafe { *eff = DROPEFFECT_COPY; }
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> { Ok(()) }
    fn Drop(&self, data: Ref<IDataObject>, _key: MODIFIERKEYS_FLAGS, _pt: &POINTL, eff: *mut DROPEFFECT) -> windows::core::Result<()> {
        let Some(obj) = data.as_ref() else { return Ok(()) };
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        unsafe {
            let mut stg: STGMEDIUM = obj.GetData(&fmt)?;
            let hdrop = HDROP(stg.u.hGlobal.0);
            let n = DragQueryFileW(hdrop, u32::MAX, None);
            let mut added = Vec::new();
            let now_ms = crate::quick::wall_ms();
            for i in 0..n {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                if len == 0 { continue; }
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                let path = String::from_utf16_lossy(&buf[..len]);
                if island_state::is_safe_shelf_path(&path) {
                    added.push(ShelfItem { path, added_utc_ms: now_ms });
                }
            }
            ReleaseStgMedium(&mut stg);
            if !added.is_empty() {
                super::add_shelf_items(added);
                *eff = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }
}

pub(super) unsafe fn ensure_registered(hwnd: HWND) {
    if hwnd.is_null() || REGISTERED.get() { return; }
    let _ = OleInitialize(None);
    let target: IDropTarget = ShelfDropTarget.into();
    if RegisterDragDrop(W_HWND(hwnd), &target).is_ok() {
        REGISTERED.set(true);
    }
}

pub(super) unsafe fn unregister(hwnd: HWND) {
    if REGISTERED.replace(false) && !hwnd.is_null() {
        let _ = RevokeDragDrop(W_HWND(hwnd));
    }
}

/// Opens a file from the shelf using the default Windows handler.
pub(super) unsafe fn open_path(path: &str) {
    if !island_state::is_safe_shelf_path(path) { return; }
    let w = wide(path);
    windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), wide("open").as_ptr(), w.as_ptr(), null(), null(), SW_SHOWNORMAL);
}

/// Places all shelf file paths onto the clipboard as `CF_HDROP` (so user can paste/drag into any app).
pub(super) unsafe fn copy_files_to_clipboard(hwnd: HWND, items: &[ShelfItem]) -> bool {
    if items.is_empty() { return false; }
    // DROPFILES header (20 bytes): pFiles=20, fWide=1, followed by double-NUL-terminated UTF-16 paths.
    let mut payload = vec![0u8; 20];
    payload[0..4].copy_from_slice(&20u32.to_le_bytes());
    payload[16..20].copy_from_slice(&1u32.to_le_bytes());
    for it in items {
        for u in it.path.encode_utf16() {
            payload.extend_from_slice(&u.to_le_bytes());
        }
        payload.extend_from_slice(&0u16.to_le_bytes());
    }
    payload.extend_from_slice(&0u16.to_le_bytes());
    if !crate::hist::open_clipboard(hwnd) { return false; }
    windows_sys::Win32::System::DataExchange::EmptyClipboard();
    let g = windows_sys::Win32::System::Memory::GlobalAlloc(windows_sys::Win32::System::Memory::GMEM_MOVEABLE, payload.len());
    let mut ok = false;
    if !g.is_null() {
        let p = windows_sys::Win32::System::Memory::GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(payload.as_ptr(), p, payload.len());
            windows_sys::Win32::System::Memory::GlobalUnlock(g);
            ok = !windows_sys::Win32::System::DataExchange::SetClipboardData(CF_HDROP.0 as u32, g as _).is_null();
        }
        if !ok { GlobalFree(g); }
    }
    windows_sys::Win32::System::DataExchange::CloseClipboard();
    ok
}
