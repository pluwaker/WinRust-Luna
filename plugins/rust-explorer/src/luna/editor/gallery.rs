//! Native Widget Gallery window (`RxLunaGallery`): search, categories, aspect-ratio S/M/L cards, restore hidden.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::tokens, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    Graphics::GdiPlus::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::{gallery_meta::{self, Category, GalleryItem}, session, ui_util};

const CLASS_NAME: &str = "RxLunaGallery";
const WIN_W_DIP: i32 = 640;
const WIN_H_DIP: i32 = 520;
const SEARCH_ID: usize = 1001;
const EN_CHANGE: usize = 0x0300;
const WM_CTLCOLOREDIT: u32 = 0x0133;

struct CardBtn { rect: RECT, size: (u8, u8), item_idx: usize }
struct GalState {
    hwnd: HWND, search: HWND, font: HFONT, edit_brush: HBRUSH,
    dpi: u32, w: i32, h: i32, cat: Category, query: String,
    scroll_y: i32, max_scroll: i32, cat_rects: Vec<(RECT, Category)>,
    add_btns: Vec<CardBtn>, items: Vec<GalleryItem>, msg: Option<String>,
}

thread_local! { static GAL: RefCell<Option<GalState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn read_edit_text(edit: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() }
}

unsafe fn paint_gallery(st: &mut GalState, dc: HDC) {
    let (w, h, dpi) = (st.w, st.h, st.dpi);
    let sc = |d| ui_util::sc(d, dpi);
    let widgets = session::draft_profile().map(|p| p.widgets).unwrap_or_default();
    st.items = gallery_meta::catalog(&widgets, st.cat, &st.query);
    st.cat_rects.clear();
    st.add_btns.clear();
    let mdc = CreateCompatibleDC(dc);
    let mbmp = CreateCompatibleBitmap(dc, w, h);
    let old = SelectObject(mdc, mbmp as HGDIOBJ);
    let bg_br = CreateSolidBrush(tokens::colorref(tokens::OPAQUE_BG));
    FillRect(mdc, &RECT { left: 0, top: 0, right: w, bottom: h }, bg_br);
    DeleteObject(bg_br as HGDIOBJ);
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(mdc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        let (face, pad, mut cx, cat_y) = (ui_util::ui_face(), sc(16), sc(16), sc(54));
        for c in Category::ALL {
            let lbl = c.label();
            let cw = sc(24) + (lbl.chars().count() as i32 * sc(7)).max(sc(42));
            let r = RECT { left: cx, top: cat_y, right: cx + cw, bottom: cat_y + sc(28) };
            let active = c == st.cat;
            let fill = if active { tokens::argb(tokens::ACCENT, 255) } else { tokens::argb(0xFFFFFF, 18) };
            let fg = if active { tokens::argb(tokens::ON_ACCENT, 255) } else { tokens::argb(tokens::FG, 225) };
            ui_util::fill_round_rect(g, r.left as f32, r.top as f32, cw as f32, sc(28) as f32, sc(14) as f32, fill, 0, 0.0);
            ui_util::draw_text_gp(g, lbl, r, &face, sc(12) as f32, active, fg, StringAlignmentCenter);
            st.cat_rects.push((r, c));
            cx += cw + sc(6);
        }
        let list_top = sc(96);
        if let Some(ref msg) = st.msg {
            ui_util::draw_text_gp(g, msg, RECT { left: pad, top: list_top - sc(10), right: w - pad, bottom: list_top + sc(16) }, &face, sc(12) as f32, true, tokens::argb(tokens::TODAY, 255), StringAlignmentNear);
        }
        let body_top = if st.msg.is_some() { list_top + sc(20) } else { list_top };
        GdipSetClipRectI(g, 0, body_top, w, (h - body_top).max(1), CombineModeReplace);
        let (card_h, gap, mut y) = (sc(84), sc(10), body_top - st.scroll_y);
        for (idx, item) in st.items.iter().enumerate() {
            let card = RECT { left: pad, top: y, right: w - pad, bottom: y + card_h };
            if card.bottom >= body_top && card.top <= h {
                ui_util::fill_round_rect(g, card.left as f32, card.top as f32, (card.right - card.left) as f32, card_h as f32, sc(14) as f32, tokens::argb(tokens::CARD_BG, 255), ui_util::rim_col(30), 1.0);
                ui_util::draw_text_gp(g, &item.title, RECT { left: card.left + sc(14), top: card.top + sc(12), right: card.left + sc(260), bottom: card.top + sc(38) }, &face, sc(14) as f32, true, tokens::argb(tokens::FG, 255), StringAlignmentNear);
                ui_util::draw_text_gp(g, &item.hint, RECT { left: card.left + sc(14), top: card.top + sc(38), right: card.left + sc(260), bottom: card.top + sc(66) }, &face, sc(11) as f32, false, tokens::argb(tokens::MUTED, 230), StringAlignmentNear);
                draw_card_buttons(g, item, idx, card, &face, dpi, &mut st.add_btns);
            }
            y += card_h + gap;
        }
        st.max_scroll = (st.items.len() as i32 * (card_h + gap) - (h - body_top - pad)).max(0);
        GdipDeleteGraphics(g);
    }
    BitBlt(dc, 0, 0, w, h, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old); DeleteObject(mbmp as HGDIOBJ); DeleteDC(mdc);
}

unsafe fn draw_card_buttons(g: *mut GpGraphics, item: &GalleryItem, idx: usize, card: RECT, face: &str, dpi: u32, out: &mut Vec<CardBtn>) {
    let sc = |d| ui_util::sc(d, dpi);
    let mut bx = card.right - sc(12);
    if item.restore_id.is_some() {
        let br = RECT { left: bx - sc(108), top: card.top + sc(24), right: bx, bottom: card.top + sc(58) };
        ui_util::fill_round_rect(g, br.left as f32, br.top as f32, sc(108) as f32, sc(34) as f32, sc(10) as f32, tokens::argb(tokens::ACCENT, 255), 0, 0.0);
        ui_util::draw_text_gp(g, t!("Показать", "Restore", tw: "復原"), br, face, sc(12) as f32, true, tokens::argb(tokens::ON_ACCENT, 255), StringAlignmentCenter);
        out.push(CardBtn { rect: br, size: (1, 1), item_idx: idx });
        return;
    }
    for &(sw, sh) in item.sizes.iter().rev() {
        let bw = sc(96);
        let br = RECT { left: bx - bw, top: card.top + sc(18), right: bx, bottom: card.top + sc(66) };
        ui_util::fill_round_rect(g, br.left as f32, br.top as f32, bw as f32, sc(48) as f32, sc(10) as f32, tokens::argb(0xFFFFFF, 20), ui_util::rim_col(36), 1.0);
        let (pw, ph) = match (sw, sh) { (1, 1) => (sc(16), sc(16)), (2, 1) => (sc(28), sc(14)), _ => (sc(24), sc(24)) };
        ui_util::fill_round_rect(g, (br.left + (bw - pw) / 2) as f32, (br.top + sc(6) + (sc(24) - ph) / 2) as f32, pw as f32, ph as f32, sc(3) as f32, tokens::argb(tokens::ACCENT, 190), 0, 0.0);
        let badge = format!("+ {}", gallery_meta::size_badge(sw, sh));
        ui_util::draw_text_gp(g, &badge, RECT { left: br.left, top: br.bottom - sc(18), right: br.right, bottom: br.bottom - sc(2) }, face, sc(10) as f32, false, tokens::argb(tokens::FG, 240), StringAlignmentCenter);
        out.push(CardBtn { rect: br, size: (sw, sh), item_idx: idx });
        bx -= bw + sc(6);
    }
}

unsafe extern "system" fn gal_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND => {
            if (wp & 0xFFFF) == SEARCH_ID && ((wp >> 16) & 0xFFFF) == EN_CHANGE {
                GAL.with_borrow_mut(|slot| {
                    if let Some(st) = slot.as_mut() { st.query = read_edit_text(st.search); st.scroll_y = 0; }
                });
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
            GAL.with_borrow_mut(|slot| {
                if let Some(st) = slot.as_mut() { st.scroll_y = (st.scroll_y - delta / 2).clamp(0, st.max_scroll); }
            });
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut changed_cat = false;
            let mut clicked: Option<(Option<String>, winrust_common::luna::WidgetKind, (u8, u8))> = None;
            GAL.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return; };
                if let Some((_, c)) = st.cat_rects.iter().find(|(r, _)| ui_util::pt_in(*r, x, y)) {
                    st.cat = *c; st.scroll_y = 0; st.msg = None; changed_cat = true;
                } else if let Some(btn) = st.add_btns.iter().find(|b| ui_util::pt_in(b.rect, x, y)) {
                    if let Some(it) = st.items.get(btn.item_idx) { clicked = Some((it.restore_id.clone(), it.kind, btn.size)); }
                }
            });
            if let Some((restore, kind, (sw, sh))) = clicked {
                let err = match restore {
                    Some(id) => session::mutate_draft(|d| d.set_visible(&id, true)).and_then(|r| r.err()).map(|e| session::place_error_text(e).to_string()),
                    None => session::add_widget(kind, sw, sh).err(),
                };
                GAL.with_borrow_mut(|slot| { if let Some(st) = slot.as_mut() { st.msg = err; } });
                InvalidateRect(h, ptr::null(), 0);
            } else if changed_cat {
                InvalidateRect(h, ptr::null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            GAL.with_borrow_mut(|slot| { if let Some(st) = slot.as_mut() { paint_gallery(st, dc); } });
            EndPaint(h, &ps);
            0
        }
        WM_CLOSE => { close(); 0 }
        WM_NCDESTROY => {
            GAL.with_borrow_mut(|slot| {
                if let Some(st) = slot.take() {
                    if !st.font.is_null() { DeleteObject(st.font as HGDIOBJ); }
                    if !st.edit_brush.is_null() { DeleteObject(st.edit_brush as HGDIOBJ); }
                }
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
    let x = mon[0] + (mon[2] - mon[0] - w) / 2;
    let y = mon[1] + (mon[3] - mon[1] - h_px) / 2;
    unsafe {
        if !REGISTERED.swap(true, Relaxed) {
            ui_util::register_class(CLASS_NAME, Some(gal_proc), ptr::null_mut());
        }
        let title = crate::w(t!("Галерея виджетов", "Widget Gallery", tw: "微件圖庫"));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            crate::w(CLASS_NAME).as_ptr(), title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x, y, w, h_px, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null(),
        );
        if hwnd.is_null() { return; }
        ui_util::apply_dark_frame(hwnd);
        let mut cr = RECT::default();
        GetClientRect(hwnd, &mut cr);
        let search = CreateWindowExW(
            0, crate::w("EDIT").as_ptr(), ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0080, // ES_AUTOHSCROLL
            sc(16), sc(14), (cr.right - sc(32)).max(120), sc(28),
            hwnd, SEARCH_ID as HMENU, GetModuleHandleW(ptr::null()), ptr::null(),
        );
        let font = ui_util::make_font(&ui_util::ui_face(), sc(13), 400);
        SendMessageW(search, WM_SETFONT, font as usize, 1);
        let cue = crate::w(t!("Поиск виджета…", "Search widgets…", tw: "搜尋微件…"));
        SendMessageW(search, 0x1501, 1, cue.as_ptr() as LPARAM); // EM_SETCUEBANNER
        let edit_brush = CreateSolidBrush(tokens::colorref(tokens::CARD_BG));
        GAL.with_borrow_mut(|slot| {
            *slot = Some(GalState {
                hwnd, search, font, edit_brush, dpi, w: cr.right.max(1), h: cr.bottom.max(1),
                cat: Category::All, query: String::new(), scroll_y: 0, max_scroll: 0,
                cat_rects: Vec::new(), add_btns: Vec::new(), items: Vec::new(), msg: None,
            });
        });
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

pub(crate) fn refresh() {
    GAL.with_borrow(|slot| {
        if let Some(st) = slot.as_ref() {
            if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } { unsafe { InvalidateRect(st.hwnd, ptr::null(), 0); } }
        }
    });
}
pub(crate) fn is_open() -> bool { GAL.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 })) }
pub(crate) fn close() {
    if let Some(hwnd) = GAL.with_borrow(|slot| slot.as_ref().map(|st| st.hwnd)) {
        if !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 } { unsafe { let _ = DestroyWindow(hwnd); } }
    }
}
