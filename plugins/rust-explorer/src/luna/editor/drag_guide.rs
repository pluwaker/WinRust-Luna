//! Transparent layered overlay (`RxLunaDragGuide`) for drag previews and click-to-place mode (A05, A06).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::luna::{Anchor, free_layout::SnapGuide, layout::dip_to_px, tokens};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::GdiPlus::{GdipCreatePen1, GdipDeletePen, GdipDrawLine, LineCapRound, GdipSetPenStartCap, GdipSetPenEndCap, UnitPixel},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE},
        WindowsAndMessaging::*,
    },
};

use super::{session, ui_util};

const CLASS_NAME: &str = "RxLunaDragGuide";
const STACK_TIMER_ID: usize = 0x57AC;
const GUIDE_CYAN_RGB: u32 = 0x64D2FF;

#[derive(Clone)]
pub(super) struct PlaceSlot {
    pub anchor: Anchor,
    pub col: u8,
    pub row: u8,
    pub rect: RECT,
    pub valid: bool,
}

enum GuideMode {
    Drag { origin: RECT, preview: Option<(RECT, bool)>, guides: Vec<SnapGuide>, stack_label: Option<String> },
    Place { widget_id: String, origin: RECT, slots: Vec<PlaceSlot>, hover: Option<usize> },
}

struct GuideState {
    hwnd: HWND,
    mon: [i32; 4],
    dpi: u32,
    interactive: bool,
    mode: GuideMode,
}

thread_local! { static GUIDE: RefCell<Option<GuideState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn local_rect(r: RECT, mon: [i32; 4]) -> RECT {
    RECT { left: r.left - mon[0], top: r.top - mon[1], right: r.right - mon[0], bottom: r.bottom - mon[1] }
}

unsafe fn draw_forbidden_x(g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics, r: RECT, col: u32, stroke: f32) {
    let pad = ((r.right - r.left).min(r.bottom - r.top) / 4).max(6);
    let mut pen: *mut windows_sys::Win32::Graphics::GdiPlus::GpPen = ptr::null_mut();
    if GdipCreatePen1(col, stroke, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipDrawLine(g, pen, (r.left + pad) as f32, (r.top + pad) as f32, (r.right - pad) as f32, (r.bottom - pad) as f32);
        GdipDrawLine(g, pen, (r.right - pad) as f32, (r.top + pad) as f32, (r.left + pad) as f32, (r.bottom - pad) as f32);
        GdipDeletePen(pen);
    }
}

unsafe fn draw_line_gp(g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, col: u32, w: f32) {
    let mut pen: *mut windows_sys::Win32::Graphics::GdiPlus::GpPen = ptr::null_mut();
    if GdipCreatePen1(col, w, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawLine(g, pen, x1, y1, x2, y2);
        GdipDeletePen(pen);
    }
}

/// Renders crisp luminous alignment guide lines (edges, centers, 16-DIP spacing) in surface pixels.
pub(crate) unsafe fn draw_snap_guides(
    g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics,
    guides: &[SnapGuide],
    dpi: u32,
) {
    let glow_w = dip_to_px(5, dpi).max(4) as f32;
    let mid_w = dip_to_px(2, dpi).max(2) as f32;
    let core_w = dip_to_px(1, dpi).max(1) as f32;
    let tick = dip_to_px(4, dpi).max(3) as f32;
    for gd in guides {
        let (x1, y1, x2, y2) = if gd.vertical {
            let x = dip_to_px(gd.coord_dip, dpi) as f32;
            (x, dip_to_px(gd.start_dip, dpi) as f32, x, dip_to_px(gd.end_dip, dpi) as f32)
        } else {
            let y = dip_to_px(gd.coord_dip, dpi) as f32;
            (dip_to_px(gd.start_dip, dpi) as f32, y, dip_to_px(gd.end_dip, dpi) as f32, y)
        };
        draw_line_gp(g, x1, y1, x2, y2, tokens::argb(GUIDE_CYAN_RGB, 62), glow_w);
        draw_line_gp(g, x1, y1, x2, y2, tokens::argb(GUIDE_CYAN_RGB, 195), mid_w);
        draw_line_gp(g, x1, y1, x2, y2, tokens::argb(0xFFFFFF, 245), core_w);
        // Subtle end ticks make spacing & alignment anchors unmistakable.
        if gd.vertical {
            draw_line_gp(g, x1 - tick, y1, x1 + tick, y1, tokens::argb(GUIDE_CYAN_RGB, 230), core_w);
            draw_line_gp(g, x2 - tick, y2, x2 + tick, y2, tokens::argb(GUIDE_CYAN_RGB, 230), core_w);
        } else {
            draw_line_gp(g, x1, y1 - tick, x1, y1 + tick, tokens::argb(GUIDE_CYAN_RGB, 230), core_w);
            draw_line_gp(g, x2, y2 - tick, x2, y2 + tick, tokens::argb(GUIDE_CYAN_RGB, 230), core_w);
        }
    }
}

unsafe fn paint(st: &GuideState) {
    let (w, h) = ((st.mon[2] - st.mon[0]).max(1), (st.mon[3] - st.mon[1]).max(1));
    let rad = ui_util::sc(tokens::WIDGET_RADIUS, st.dpi) as f32;
    let stroke = ui_util::sc(2, st.dpi).max(2) as f32;
    let accent = tokens::ACCENT;
    let red = tokens::TODAY;
    ui_util::with_layered_surface(st.hwnd, w, h, |g, _| {
        match &st.mode {
            GuideMode::Drag { origin, preview, guides, stack_label } => {
                if !guides.is_empty() { draw_snap_guides(g, guides, st.dpi); }
                let o = local_rect(*origin, st.mon);
                ui_util::fill_round_rect(g, o.left as f32, o.top as f32, (o.right - o.left) as f32, (o.bottom - o.top) as f32, rad, tokens::argb(0xFFFFFF, 46), tokens::argb(0xFFFFFF, 96), 1.5);
                if let Some((pr, valid)) = preview {
                    let lr = local_rect(*pr, st.mon);
                    let (fill, rim) = if stack_label.is_some() { (tokens::argb(accent, 64), tokens::argb(accent, 255)) }
                        else if *valid { (tokens::argb(GUIDE_CYAN_RGB, 34), tokens::argb(GUIDE_CYAN_RGB, 235)) }
                        else { (tokens::argb(red, 48), tokens::argb(red, 235)) };
                    ui_util::fill_round_rect(g, lr.left as f32, lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, rad, fill, rim, stroke);
                    if !*valid && stack_label.is_none() { draw_forbidden_x(g, lr, tokens::argb(red, 235), stroke); }
                    if let Some(lbl) = stack_label {
                        let pw = ui_util::sc(92, st.dpi);
                        let ph = ui_util::sc(26, st.dpi);
                        let px = ((lr.left + lr.right - pw) / 2).max(4);
                        let py = ((lr.top + lr.bottom - ph) / 2).max(4);
                        let badge = RECT { left: px, top: py, right: px + pw, bottom: py + ph };
                        ui_util::fill_round_rect(g, px as f32, py as f32, pw as f32, ph as f32, (ph / 2) as f32, tokens::argb(accent, 248), 0, 0.0);
                        ui_util::draw_text_gp(g, lbl, badge, &ui_util::ui_face(), ui_util::sc(12, st.dpi) as f32, true, tokens::argb(tokens::ON_ACCENT, 255), windows_sys::Win32::Graphics::GdiPlus::StringAlignmentCenter);
                    }
                }
            }
            GuideMode::Place { origin, slots, hover, .. } => {
                // Subtle translucent click target covering the grid so empty cells receive hits cleanly.
                ui_util::fill_round_rect(g, 0.0, 0.0, w as f32, h as f32, 0.0, tokens::argb(0x000000, 18), 0, 0.0);
                let o = local_rect(*origin, st.mon);
                ui_util::fill_round_rect(g, o.left as f32, o.top as f32, (o.right - o.left) as f32, (o.bottom - o.top) as f32, rad, tokens::argb(0xFFFFFF, 76), tokens::argb(0xFFFFFF, 120), 1.5);
                for (i, s) in slots.iter().enumerate() {
                    let lr = local_rect(s.rect, st.mon);
                    let is_hov = *hover == Some(i);
                    let (fill, rim, sw) = if s.valid {
                        if is_hov { (tokens::argb(accent, 68), tokens::argb(accent, 245), stroke) }
                        else { (tokens::argb(accent, 24), tokens::argb(accent, 110), 1.25) }
                    } else if is_hov {
                        (tokens::argb(red, 48), tokens::argb(red, 220), stroke)
                    } else { continue; };
                    ui_util::fill_round_rect(g, lr.left as f32, lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, rad, fill, rim, sw);
                    if is_hov && !s.valid { draw_forbidden_x(g, lr, tokens::argb(red, 235), stroke); }
                }
            }
        }
    });
}

unsafe fn ensure_window(owner: HWND, mon: [i32; 4], interactive: bool) -> HWND {
    let reuse = GUIDE.with_borrow(|slot| slot.as_ref().filter(|st| st.interactive == interactive && st.mon == mon && !st.hwnd.is_null() && IsWindow(st.hwnd) != 0).map(|st| st.hwnd));
    if let Some(h) = reuse { return h; }
    close();
    if !REGISTERED.swap(true, Relaxed) { ui_util::register_class(CLASS_NAME, Some(guide_proc), ptr::null_mut()); }
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | if interactive { 0 } else { WS_EX_TRANSPARENT | WS_EX_NOACTIVATE };
    let (w, h) = ((mon[2] - mon[0]).max(1), (mon[3] - mon[1]).max(1));
    let hwnd = CreateWindowExW(ex, crate::w(CLASS_NAME).as_ptr(), ptr::null(), WS_POPUP, mon[0], mon[1], w, h, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
    if !hwnd.is_null() {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, mon[0], mon[1], w, h, SWP_SHOWWINDOW | if interactive { 0 } else { SWP_NOACTIVATE });
    }
    hwnd
}

unsafe extern "system" fn guide_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            let hand = GUIDE.with_borrow(|slot| matches!(slot.as_ref().map(|s| &s.mode), Some(GuideMode::Place { slots, hover: Some(i), .. }) if slots.get(*i).is_some_and(|s| s.valid)));
            ui_util::set_cursor_hand(hand);
            1
        }
        WM_MOUSEMOVE => {
            let (lx, ly) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            GUIDE.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return; };
                if let GuideMode::Place { slots, hover, .. } = &mut st.mode {
                    let (sx, sy) = (lx + st.mon[0], ly + st.mon[1]);
                    let next = slots.iter().position(|s| ui_util::pt_in(s.rect, sx, sy));
                    if next != *hover { *hover = next; paint(st); }
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (lx, ly) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let picked = GUIDE.with_borrow(|slot| {
                let st = slot.as_ref()?;
                let GuideMode::Place { widget_id, slots, .. } = &st.mode else { return None; };
                let (sx, sy) = (lx + st.mon[0], ly + st.mon[1]);
                let hit = slots.iter().find(|s| ui_util::pt_in(s.rect, sx, sy))?;
                Some((widget_id.clone(), hit.anchor, hit.col, hit.row, hit.valid))
            });
            if let Some((id, a, c, r, valid)) = picked {
                session::on_place_pick(&id, a, c, r, valid);
            } else {
                close();
            }
            0
        }
        WM_RBUTTONUP => { close(); 0 }
        WM_TIMER if wp == STACK_TIMER_ID => {
            KillTimer(h, STACK_TIMER_ID);
            session::on_stack_hold_tick();
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE as WPARAM => { close(); 0 }
        WM_NCDESTROY => {
            GUIDE.with_borrow_mut(|slot| if slot.as_ref().is_some_and(|st| st.hwnd == h) { *slot = None; });
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_drag(
    owner: HWND,
    mon: [i32; 4],
    dpi: u32,
    origin: RECT,
    preview: Option<(RECT, bool)>,
    guides: Vec<SnapGuide>,
    stack_label: Option<String>,
    arm_stack_timer: bool,
) {
    unsafe {
        let hwnd = ensure_window(owner, mon, false);
        if hwnd.is_null() { return; }
        let st = GuideState { hwnd, mon, dpi, interactive: false, mode: GuideMode::Drag { origin, preview, guides, stack_label } };
        paint(&st);
        if arm_stack_timer {
            SetTimer(hwnd, STACK_TIMER_ID, super::session_math::STACK_HOLD_MS as u32 + 10, None);
        } else {
            KillTimer(hwnd, STACK_TIMER_ID);
        }
        GUIDE.with_borrow_mut(|slot| *slot = Some(st));
    }
}

pub(super) fn show_place(owner: HWND, mon: [i32; 4], dpi: u32, widget_id: String, origin: RECT, slots: Vec<PlaceSlot>) {
    unsafe {
        let hwnd = ensure_window(owner, mon, true);
        if hwnd.is_null() { return; }
        let st = GuideState { hwnd, mon, dpi, interactive: true, mode: GuideMode::Place { widget_id, origin, slots, hover: None } };
        paint(&st);
        let _ = SetFocus(hwnd);
        GUIDE.with_borrow_mut(|slot| *slot = Some(st));
    }
}

pub(super) fn is_placing() -> bool {
    GUIDE.with_borrow(|slot| slot.as_ref().is_some_and(|st| st.interactive && !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 }))
}

pub(super) fn close() {
    if let Some(st) = GUIDE.with_borrow_mut(|slot| slot.take()) {
        if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } {
            unsafe {
                KillTimer(st.hwnd, STACK_TIMER_ID);
                let _ = DestroyWindow(st.hwnd);
            }
        }
    }
}
