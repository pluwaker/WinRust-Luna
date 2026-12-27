//! Native Widget Gallery window (`RxLunaGallery`): search, categories, aspect-ratio S/M/L cards, restore hidden.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::tokens, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::{ReleaseCapture, SetCapture}, WindowsAndMessaging::*},
};

use super::{builder_dialog, gallery_draw::paint_gallery, gallery_meta::{Category, GalleryItem}, session, ui_util};

const CLASS_NAME: &str = "RxLunaGallery";
const WIN_W_DIP: i32 = 640;
const WIN_H_DIP: i32 = 520;
const SEARCH_ID: usize = 1001;
const EN_CHANGE: usize = 0x0300;
const WM_CTLCOLOREDIT: u32 = 0x0133;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GHit { None, Cat(Category), Btn(usize), Builder }
pub(super) struct CardBtn { pub rect: RECT, pub size: (u8, u8), pub item_idx: usize }
pub(super) struct GalState {
    pub hwnd: HWND, pub search: HWND, pub font: HFONT, pub edit_brush: HBRUSH,
    pub dpi: u32, pub w: i32, pub h: i32, pub cat: Category, pub query: String,
    pub scroll_y: i32, pub max_scroll: i32, pub cat_rects: Vec<(RECT, Category)>,
    pub builder_rect: RECT, pub add_btns: Vec<CardBtn>, pub items: Vec<GalleryItem>, pub msg: Option<String>,
    pub hover: GHit, pub pressed: GHit,
}

thread_local! { static GAL: RefCell<Option<GalState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn hit_gal(st: &GalState, x: i32, y: i32) -> GHit {
    if ui_util::pt_in(st.builder_rect, x, y) { return GHit::Builder; }
    if let Some((_, c)) = st.cat_rects.iter().find(|(r, _)| ui_util::pt_in(*r, x, y)) { return GHit::Cat(*c); }
    if let Some((i, _)) = st.add_btns.iter().enumerate().find(|(_, b)| ui_util::pt_in(b.rect, x, y)) { return GHit::Btn(i); }
    GHit::None
}

fn read_edit_text(edit: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() }
}

unsafe extern "system" fn gal_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND => {
            if (wp & 0xFFFF) == SEARCH_ID && ((wp >> 16) & 0xFFFF) == EN_CHANGE {
                GAL.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.query = read_edit_text(st.search); st.scroll_y = 0; });
                InvalidateRect(h, ptr::null(), 0);
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wp as HDC;
            SetTextColor(hdc, tokens::colorref(tokens::FG));
            SetBkColor(hdc, tokens::colorref(tokens::CARD_BG));
            GAL.with_borrow(|slot| slot.as_ref().map_or(0, |st| st.edit_brush as isize))
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as u16 as i16) as i32;
            GAL.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.scroll_y = (st.scroll_y - delta / 2).clamp(0, st.max_scroll); });
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) != 1 || wp as HWND != h { return DefWindowProcW(h, m, wp, lp); }
            let mut pt = POINT::default(); GetCursorPos(&mut pt); ScreenToClient(h, &mut pt);
            let hand = GAL.with_borrow(|slot| slot.as_ref().is_some_and(|st| hit_gal(st, pt.x, pt.y) != GHit::None));
            ui_util::set_cursor_hand(hand);
            1
        }
        WM_MOUSEMOVE => {
            ui_util::track_leave(h);
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let dirty = GAL.with_borrow_mut(|slot| slot.as_mut().and_then(|st| {
                let next = hit_gal(st, x, y);
                (next != st.hover).then(|| { st.hover = next; })
            }));
            if dirty.is_some() { InvalidateRect(h, ptr::null(), 0); }
            0
        }
        ui_util::WM_MOUSELEAVE => {
            let dirty = GAL.with_borrow_mut(|slot| slot.as_mut().and_then(|st| {
                (st.hover != GHit::None || st.pressed != GHit::None).then(|| { st.hover = GHit::None; st.pressed = GHit::None; })
            }));
            if dirty.is_some() { InvalidateRect(h, ptr::null(), 0); }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let hit = GAL.with_borrow_mut(|slot| { let st = slot.as_mut()?; let g = hit_gal(st, x, y); st.pressed = g; st.hover = g; Some(g) }).unwrap_or(GHit::None);
            if hit != GHit::None { SetCapture(h); InvalidateRect(h, ptr::null(), 0); }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut had_press = false;
            let mut open_builder = false;
            let mut clicked: Option<(Option<String>, winrust_common::luna::WidgetKind, (u8, u8))> = None;
            GAL.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return; };
                let p = std::mem::replace(&mut st.pressed, GHit::None);
                had_press = p != GHit::None;
                let now = hit_gal(st, x, y); st.hover = now;
                if p == now {
                    match now {
                        GHit::Cat(c) => { st.cat = c; st.scroll_y = 0; st.msg = None; }
                        GHit::Builder => { open_builder = true; }
                        GHit::Btn(i) => if let Some(it) = st.add_btns.get(i).and_then(|b| st.items.get(b.item_idx).map(|it| (it, b.size))) {
                            clicked = Some((it.0.restore_id.clone(), it.0.kind, it.1));
                        },
                        GHit::None => {}
                    }
                }
            });
            if had_press { ReleaseCapture(); }
            if open_builder { builder_dialog::open(h); }
            if let Some((restore, kind, (sw, sh))) = clicked {
                let err = match restore {
                    Some(id) => session::mutate_draft(|d| d.restore_or_place(&id)).and_then(|r| r.err()).map(|e| session::place_error_text(e).to_string()),
                    None => session::add_widget(kind, sw, sh).err(),
                };
                GAL.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.msg = err; });
            }
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            GAL.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { paint_gallery(st, dc); });
            EndPaint(h, &ps);
            0
        }
        WM_CLOSE => { close(); 0 }
        WM_NCDESTROY => {
            GAL.with_borrow_mut(|slot| if let Some(st) = slot.take() {
                if !st.font.is_null() { DeleteObject(st.font as HGDIOBJ); }
                if !st.edit_brush.is_null() { DeleteObject(st.edit_brush as HGDIOBJ); }
            });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn show(owner: HWND) {
    if is_open() { refresh(); return; }
    let (mon, dpi) = ui_util::primary_monitor();
    let sc = |d| ui_util::sc(d, dpi);
    let (w, h_px) = (sc(WIN_W_DIP), sc(WIN_H_DIP));
    let (x, y) = (mon[0] + (mon[2] - mon[0] - w) / 2, mon[1] + (mon[3] - mon[1] - h_px) / 2);
    unsafe {
        if !REGISTERED.swap(true, Relaxed) { ui_util::register_class(CLASS_NAME, Some(gal_proc), ptr::null_mut()); }
        let title = crate::w(t!("Галерея виджетов", "Widget Gallery", tw: "微件圖庫"));
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, crate::w(CLASS_NAME).as_ptr(), title.as_ptr(), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, x, y, w, h_px, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
        if hwnd.is_null() { return; }
        ui_util::apply_dark_frame(hwnd);
        let mut cr = RECT::default(); GetClientRect(hwnd, &mut cr);
        let search_w = (cr.right - sc(178)).max(120);
        let search = CreateWindowExW(0, crate::w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0080, sc(16), sc(14), search_w, sc(28), hwnd, SEARCH_ID as HMENU, GetModuleHandleW(ptr::null()), ptr::null());
        let builder_rect = RECT { left: sc(16) + search_w + sc(10), top: sc(14), right: cr.right - sc(16), bottom: sc(42) };
        let font = ui_util::make_font(&ui_util::ui_face(), sc(13), 400);
        SendMessageW(search, WM_SETFONT, font as usize, 1);
        let cue = crate::w(t!("Поиск виджета…", "Search widgets…", tw: "搜尋微件…"));
        SendMessageW(search, 0x1501, 1, cue.as_ptr() as LPARAM);
        let edit_brush = CreateSolidBrush(tokens::colorref(tokens::CARD_BG));
        GAL.with_borrow_mut(|slot| {
            *slot = Some(GalState {
                hwnd, search, font, edit_brush, dpi, w: cr.right.max(1), h: cr.bottom.max(1),
                cat: Category::All, query: String::new(), scroll_y: 0, max_scroll: 0,
                cat_rects: Vec::new(), builder_rect, add_btns: Vec::new(), items: Vec::new(), msg: None,
                hover: GHit::None, pressed: GHit::None,
            });
        });
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

pub(crate) fn refresh() {
    GAL.with_borrow(|slot| if let Some(st) = slot.as_ref() { if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } { unsafe { InvalidateRect(st.hwnd, ptr::null(), 0); } } });
}
pub(crate) fn is_open() -> bool { GAL.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 })) }
pub(crate) fn close() {
    if let Some(hwnd) = GAL.with_borrow(|slot| slot.as_ref().map(|st| st.hwnd)) {
        if !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 } { unsafe { let _ = DestroyWindow(hwnd); } }
    }
}
