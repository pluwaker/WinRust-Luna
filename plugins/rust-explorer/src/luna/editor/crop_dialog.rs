//! Native Photo Crop dialog (`RxLunaCrop`): live rounded preview, drag/wheel, X/Y/Zoom sliders.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::{self, assets, tokens}, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Gdi::*, GdiPlus::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::{ReleaseCapture, SetCapture}, WindowsAndMessaging::*},
};

use super::{photo_picker, session, ui_util};

const CLASS_NAME: &str = "RxLunaCrop";
const ID_SX: usize = 2001;
const ID_SY: usize = 2002;
const ID_SZ: usize = 2003;
const ID_RESET: usize = 2004;
const ID_APPLY: usize = 2005;
const ID_CANCEL: usize = 2006;
const TBM_GETPOS: u32 = 0x0400;
const TBM_SETPOS: u32 = 0x0405;
const TBM_SETRANGEMIN: u32 = 0x0407;
const TBM_SETRANGEMAX: u32 = 0x0408;

struct CropState {
    hwnd: HWND, owner: HWND, widget_id: String, asset_id: String,
    src_w: u32, src_h: u32, dst_w: u32, dst_h: u32, pixels: Vec<u8>,
    crop_x: u8, crop_y: u8, zoom: u16, dragging: bool, hover_preview: bool, drag_pt: (i32, i32),
    sx: HWND, sy: HWND, sz: HWND, preview: RECT, font: HFONT, dpi: u32,
}

thread_local! { static CROP: RefCell<Option<CropState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

unsafe fn sync_sliders(st: &CropState) {
    SendMessageW(st.sx, TBM_SETPOS, 1, st.crop_x as isize);
    SendMessageW(st.sy, TBM_SETPOS, 1, st.crop_y as isize);
    SendMessageW(st.sz, TBM_SETPOS, 1, st.zoom as isize);
}

unsafe fn paint_crop(st: &CropState, dc: HDC) {
    let mut cr = RECT::default();
    GetClientRect(st.hwnd, &mut cr);
    let bg = CreateSolidBrush(tokens::colorref(tokens::OPAQUE_BG));
    FillRect(dc, &cr, bg); DeleteObject(bg as HGDIOBJ);
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
    let (sc, face, pr) = (|d| ui_util::sc(d, st.dpi), ui_util::ui_face(), st.preview);
    let (pw, ph) = ((pr.right - pr.left).max(1) as f32, (pr.bottom - pr.top).max(1) as f32);
    let mut path: *mut GpPath = ptr::null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
        ui_util::add_round_rect(path, pr.left as f32, pr.top as f32, pw, ph, sc(20) as f32);
        GdipSetClipPath(g, path, CombineModeReplace);
        if !st.pixels.is_empty() && st.src_w > 0 && st.src_h > 0 {
            let mut bmp: *mut GpBitmap = ptr::null_mut();
            if GdipCreateBitmapFromScan0(st.src_w as i32, st.src_h as i32, st.src_w as i32 * 4, 0x0002_2009, st.pixels.as_ptr() as *mut u8, &mut bmp) == 0 && !bmp.is_null() {
                let [cx, cy, cw, ch] = assets::crop_source_rect(st.src_w, st.src_h, st.dst_w, st.dst_h, st.crop_x, st.crop_y, st.zoom);
                GdipDrawImageRectRect(g, bmp as *mut GpImage, pr.left as f32, pr.top as f32, pw, ph, cx, cy, cw, ch, UnitPixel, ptr::null_mut(), 0, ptr::null_mut());
                GdipDisposeImage(bmp as *mut GpImage);
            }
        }
        GdipResetClip(g);
        let mut pen: *mut GpPen = ptr::null_mut();
        let (rim_a, rim_w) = if st.dragging { (220, 2.0) } else if st.hover_preview { (150, 2.0) } else { (70, 1.5) };
        let rim_c = if st.dragging || st.hover_preview { tokens::argb(tokens::ACCENT, rim_a) } else { ui_util::rim_col(rim_a) };
        if GdipCreatePen1(rim_c, rim_w, UnitPixel, &mut pen) == 0 && !pen.is_null() { GdipDrawPath(g, pen, path); GdipDeletePen(pen); }
        GdipDeletePath(path);
    }
    let (lbl_y, lx) = (pr.bottom + sc(16), sc(20));
    let rows = [(format!("X: {}%", st.crop_x), 0), (format!("Y: {}%", st.crop_y), sc(36)), (format!("{}: {}%", t!("Масштаб", "Zoom", tw: "縮放"), st.zoom), sc(72))];
    for (txt, dy) in rows {
        ui_util::draw_text_gp(g, &txt, RECT { left: lx, top: lbl_y + dy, right: sc(136), bottom: lbl_y + dy + sc(26) }, &face, sc(12) as f32, false, tokens::argb(tokens::FG, 240), StringAlignmentNear);
    }
    GdipDeleteGraphics(g);
}

fn apply_crop(owner: HWND, id: &str, asset: &str, cx: u8, cy: u8, z: u16) {
    if session::is_active() {
        let _ = session::mutate_draft(|d| d.set_photo(id, asset, cx, cy, z));
        super::super::widgets::refresh_photo_asset(asset);
        return;
    }
    let mut profile = luna::load();
    if let Some(w) = profile.widgets.iter_mut().find(|w| w.id == id) {
        w.asset_id = asset.into(); w.crop_x = cx; w.crop_y = cy; w.zoom = z.clamp(100, 300);
        match luna::commit_draft(&profile) {
            Result::Ok(_) => { super::super::widgets::refresh_photo_asset(asset); if !owner.is_null() { super::super::sync(owner); } }
            Err(e) => crate::warn(owner, &e.to_string()),
        }
    }
}

unsafe extern "system" fn crop_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_HSCROLL => {
            CROP.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() {
                st.crop_x = SendMessageW(st.sx, TBM_GETPOS, 0, 0).clamp(0, 100) as u8;
                st.crop_y = SendMessageW(st.sy, TBM_GETPOS, 0, 0).clamp(0, 100) as u8;
                st.zoom = SendMessageW(st.sz, TBM_GETPOS, 0, 0).clamp(100, 300) as u16;
            });
            InvalidateRect(h, ptr::null(), 0); 0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as u16 as i16) as i32;
            CROP.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() {
                st.zoom = (st.zoom as i32 + if delta > 0 { 10 } else { -10 }).clamp(100, 300) as u16;
                sync_sliders(st);
            });
            InvalidateRect(h, ptr::null(), 0); 0
        }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) != 1 || wp as HWND != h { return DefWindowProcW(h, m, wp, lp); }
            let mut pt = POINT::default(); GetCursorPos(&mut pt); ScreenToClient(h, &mut pt);
            let over = CROP.with_borrow(|slot| slot.as_ref().is_some_and(|st| st.dragging || ui_util::pt_in(st.preview, pt.x, pt.y)));
            ui_util::set_cursor_hand(over); 1
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let hit = CROP.with_borrow_mut(|slot| slot.as_mut().and_then(|st| {
                ui_util::pt_in(st.preview, x, y).then(|| { st.dragging = true; st.drag_pt = (x, y); })
            }));
            if hit.is_some() { SetCapture(h); InvalidateRect(h, ptr::null(), 0); } 0
        }
        WM_MOUSEMOVE => {
            ui_util::track_leave(h);
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let dirty = CROP.with_borrow_mut(|slot| slot.as_mut().and_then(|st| {
                let hover = ui_util::pt_in(st.preview, x, y);
                let mut changed = hover != st.hover_preview;
                st.hover_preview = hover;
                if st.dragging {
                    let (dx, dy) = (x - st.drag_pt.0, y - st.drag_pt.1); st.drag_pt = (x, y);
                    st.crop_x = (st.crop_x as i32 - dx / 2).clamp(0, 100) as u8;
                    st.crop_y = (st.crop_y as i32 - dy / 2).clamp(0, 100) as u8;
                    sync_sliders(st); changed = true;
                }
                changed.then_some(())
            }));
            if dirty.is_some() { InvalidateRect(h, ptr::null(), 0); } 0
        }
        ui_util::WM_MOUSELEAVE => {
            let dirty = CROP.with_borrow_mut(|slot| slot.as_mut().and_then(|st| st.hover_preview.then(|| st.hover_preview = false)));
            if dirty.is_some() { InvalidateRect(h, ptr::null(), 0); } 0
        }
        WM_LBUTTONUP => {
            let was = CROP.with_borrow_mut(|slot| slot.as_mut().is_some_and(|st| std::mem::replace(&mut st.dragging, false)));
            if was { ReleaseCapture(); InvalidateRect(h, ptr::null(), 0); } 0
        }
        WM_COMMAND => {
            match wp & 0xFFFF {
                ID_RESET => {
                    CROP.with_borrow_mut(|slot| if let Some(st) = slot.as_mut() { st.crop_x = 50; st.crop_y = 50; st.zoom = 100; sync_sliders(st); });
                    InvalidateRect(h, ptr::null(), 0);
                }
                ID_APPLY => {
                    if let Some((owner, id, asset, cx, cy, z)) = CROP.with_borrow(|slot| slot.as_ref().map(|st| (st.owner, st.widget_id.clone(), st.asset_id.clone(), st.crop_x, st.crop_y, st.zoom))) {
                        apply_crop(owner, &id, &asset, cx, cy, z);
                    }
                    DestroyWindow(h);
                }
                ID_CANCEL => { DestroyWindow(h); }
                _ => {}
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            CROP.with_borrow(|slot| if let Some(st) = slot.as_ref() { paint_crop(st, dc); });
            EndPaint(h, &ps); 0
        }
        WM_CLOSE => { DestroyWindow(h); 0 }
        WM_NCDESTROY => {
            CROP.with_borrow_mut(|slot| if let Some(st) = slot.take() { if !st.font.is_null() { DeleteObject(st.font as HGDIOBJ); } }); 0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn open(owner: HWND, widget_id: &str) {
    let Some(w) = session::find_widget(widget_id).or_else(|| luna::load().widgets.into_iter().find(|w| w.id == widget_id)) else { return; };
    let Some(path) = assets::asset_path(&w.asset_id) else { return; };
    let Result::Ok(bytes) = std::fs::read(&path) else { crate::warn(owner, t!("Файл фото не найден.", "Photo file not found.", tw: "找不到照片檔案。")); return; };
    let Some((sw, sh, pixels)) = photo_picker::decode_wic_rgba(&bytes) else { crate::warn(owner, t!("Не удалось декодировать фото.", "Couldn't decode photo.", tw: "無法解碼照片。")); return; };
    let (mon, dpi) = ui_util::primary_monitor();
    let sc = |d| ui_util::sc(d, dpi);
    let (win_w, win_h) = (sc(420), sc(490));
    let (x, y) = (mon[0] + (mon[2] - mon[0] - win_w) / 2, mon[1] + (mon[3] - mon[1] - win_h) / 2);
    unsafe {
        if !REGISTERED.swap(true, Relaxed) { ui_util::register_class(CLASS_NAME, Some(crop_proc), ptr::null_mut()); }
        let title = crate::w(t!("Кадрирование фото", "Crop photo", tw: "裁切照片"));
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, crate::w(CLASS_NAME).as_ptr(), title.as_ptr(), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, x, y, win_w, win_h, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
        if hwnd.is_null() { return; }
        ui_util::apply_dark_frame(hwnd);
        let mut cr = RECT::default(); GetClientRect(hwnd, &mut cr);
        let (pw, ph) = match (w.w, w.h) { (2, 1) => (sc(320), sc(160)), _ => (sc(240), sc(240)) };
        let preview = RECT { left: (cr.right - pw) / 2, top: sc(16) + (sc(240) - ph) / 2, right: (cr.right + pw) / 2, bottom: sc(16) + (sc(240) + ph) / 2 };
        let mk_slider = |id: usize, ry: i32, lo: isize, hi: isize, val: isize| {
            let s = CreateWindowExW(0, crate::w("msctls_trackbar32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | TBS_HORZ, sc(140), ry, (cr.right - sc(160)).max(120), sc(28), hwnd, id as HMENU, GetModuleHandleW(ptr::null()), ptr::null());
            SendMessageW(s, TBM_SETRANGEMIN, 0, lo); SendMessageW(s, TBM_SETRANGEMAX, 0, hi); SendMessageW(s, TBM_SETPOS, 1, val); s
        };
        let ly = preview.bottom + sc(16);
        let (sx, sy, sz) = (mk_slider(ID_SX, ly, 0, 100, w.crop_x as isize), mk_slider(ID_SY, ly + sc(36), 0, 100, w.crop_y as isize), mk_slider(ID_SZ, ly + sc(72), 100, 300, w.zoom as isize));
        let (font, by) = (ui_util::make_font(&ui_util::ui_face(), sc(12), 400), cr.bottom - sc(46));
        let mk_btn = |id: usize, bx: i32, bw: i32, txt: &str| {
            let b = CreateWindowExW(0, crate::w("BUTTON").as_ptr(), crate::w(txt).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP, bx, by, bw, sc(30), hwnd, id as HMENU, GetModuleHandleW(ptr::null()), ptr::null());
            SendMessageW(b, WM_SETFONT, font as usize, 1);
        };
        mk_btn(ID_RESET, sc(20), sc(92), t!("Сбросить", "Reset", tw: "重設"));
        mk_btn(ID_CANCEL, cr.right - sc(204), sc(86), t!("Отмена", "Cancel", tw: "取消"));
        mk_btn(ID_APPLY, cr.right - sc(110), sc(90), t!("Применить", "Apply", tw: "套用"));
        CROP.with_borrow_mut(|slot| {
            *slot = Some(CropState {
                hwnd, owner, widget_id: widget_id.into(), asset_id: w.asset_id, src_w: sw, src_h: sh,
                dst_w: w.w as u32, dst_h: w.h as u32, pixels, crop_x: w.crop_x, crop_y: w.crop_y,
                zoom: w.zoom.clamp(100, 300), dragging: false, hover_preview: false, drag_pt: (0, 0), sx, sy, sz, preview, font, dpi,
            });
        });
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}
