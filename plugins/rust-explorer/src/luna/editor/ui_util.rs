//! Shared Win32, DPI, GDI+ rounded surface, and font helpers for Luna edit-mode UI.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr};
use winrust_common::luna::{layout::dip_to_px, tokens};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::*,
        GdiPlus::*,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::{
            GetSystemMetrics, GetWindowRect, IDC_ARROW, IDC_HAND, LoadCursorW, RegisterClassExW,
            SM_CXSCREEN, SM_CYSCREEN, SetCursor, ULW_ALPHA, UpdateLayeredWindow, WNDCLASSEXW, WNDPROC,
        },
    },
};

pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;

pub(super) const PX_PARGB: i32 = 0x000E_200B;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: i32 = 2;

pub(super) fn primary_monitor() -> ([i32; 4], u32) {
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

pub(super) fn sc(dip: i32, dpi: u32) -> i32 {
    dip_to_px(dip, dpi)
}

pub(super) fn ui_face() -> String {
    winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string())
}

pub(super) unsafe fn register_class(name: &str, proc: WNDPROC, brush: HBRUSH) {
    let cls = crate::w(name);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc,
        hInstance: GetModuleHandleW(ptr::null()),
        hbrBackground: brush,
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassExW(&wc);
}

pub(super) unsafe fn apply_dark_frame(h: HWND) {
    let dark: i32 = 1;
    let round: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const i32).cast(), 4);
    let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&round as *const i32).cast(), 4);
}

pub(super) unsafe fn make_font(face: &str, px: i32, weight: i32) -> HFONT {
    let wide = crate::w(face);
    CreateFontW(
        -px.max(8), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32,
        wide.as_ptr(),
    )
}

pub(super) unsafe fn add_round_rect(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    if r > 0.5 {
        let d = r * 2.0;
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    } else {
        GdipAddPathRectangle(path, x, y, w, h);
    }
}

pub(super) unsafe fn fill_round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, fill_argb: u32, stroke_argb: u32, stroke_w: f32) {
    let mut path: *mut GpPath = ptr::null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() { return; }
    add_round_rect(path, x, y, w, h, r);
    if (fill_argb >> 24) > 0 {
        let mut br: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(fill_argb, &mut br) == 0 && !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
    if (stroke_argb >> 24) > 0 && stroke_w > 0.0 {
        let mut pen: *mut GpPen = ptr::null_mut();
        if GdipCreatePen1(stroke_argb, stroke_w, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

pub(super) unsafe fn draw_text_gp(g: *mut GpGraphics, text: &str, r: RECT, face: &str, px: f32, bold: bool, argb: u32, align: StringAlignment) {
    let mut fam: *mut GpFontFamily = ptr::null_mut();
    let mut font: *mut GpFont = ptr::null_mut();
    let style = if bold { FontStyleBold } else { FontStyleRegular };
    for cand in [face, "Segoe UI"] {
        if GdipCreateFontFamilyFromName(crate::w(cand).as_ptr(), ptr::null_mut(), &mut fam) == 0 && !fam.is_null() {
            if GdipCreateFont(fam, px.max(8.0), style, UnitPixel, &mut font) == 0 && !font.is_null() { break; }
            GdipDeleteFontFamily(fam);
            fam = ptr::null_mut();
        }
    }
    if font.is_null() {
        if !fam.is_null() { GdipDeleteFontFamily(fam); }
        return;
    }
    let mut fmt: *mut GpStringFormat = ptr::null_mut();
    let mut br: *mut GpSolidFill = ptr::null_mut();
    if GdipCreateStringFormat(0, 0, &mut fmt) == 0 && !fmt.is_null()
        && GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null()
    {
        GdipSetStringFormatAlign(fmt, align);
        GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
        GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
        GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap);
        let rf = RectF {
            X: r.left as f32,
            Y: r.top as f32,
            Width: (r.right - r.left).max(1) as f32,
            Height: (r.bottom - r.top).max(1) as f32,
        };
        let wide = crate::w(text);
        GdipDrawString(g, wide.as_ptr(), -1, font, &rf, fmt, br as *mut GpBrush);
    }
    if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
    if !fmt.is_null() { GdipDeleteStringFormat(fmt); }
    GdipDeleteFont(font);
    if !fam.is_null() { GdipDeleteFontFamily(fam); }
}

pub(super) unsafe fn with_layered_surface<F: FnOnce(*mut GpGraphics, HDC)>(h: HWND, w: i32, h_px: i32, draw: F) {
    if h.is_null() || w <= 0 || h_px <= 0 { return; }
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h_px;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut std::ffi::c_void = ptr::null_mut();
    let bmp = CreateDIBSection(ptr::null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if bmp.is_null() || bits.is_null() { return; }
    ptr::write_bytes(bits as *mut u32, 0, (w * h_px) as usize);

    let screen = GetDC(ptr::null_mut());
    let mdc = CreateCompatibleDC(screen);
    ReleaseDC(ptr::null_mut(), screen);
    if !mdc.is_null() {
        let old = SelectObject(mdc, bmp as HGDIOBJ);
        let mut gp_bmp: *mut GpBitmap = ptr::null_mut();
        if GdipCreateBitmapFromScan0(w, h_px, w * 4, PX_PARGB, bits as *mut u8, &mut gp_bmp) == 0 && !gp_bmp.is_null() {
            let mut g: *mut GpGraphics = ptr::null_mut();
            if GdipGetImageGraphicsContext(gp_bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
                draw(g, mdc);
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(gp_bmp as *mut GpImage);
        }
        GdiFlush();
        let mut wr = RECT::default();
        GetWindowRect(h, &mut wr);
        let mut pt_dst = POINT { x: wr.left, y: wr.top };
        let size = SIZE { cx: w, cy: h_px };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        #[allow(clippy::unnecessary_mut_passed)]
        UpdateLayeredWindow(h, ptr::null_mut(), &mut pt_dst, &size, mdc, &pt_src, 0, &blend, ULW_ALPHA);
        SelectObject(mdc, old);
        DeleteDC(mdc);
    }
    DeleteObject(bmp as HGDIOBJ);
}

pub(super) fn pt_in(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub(super) const fn panel_bg(alpha: u8) -> u32 {
    tokens::argb(tokens::CARD_BG, alpha)
}

pub(super) const fn rim_col(alpha: u8) -> u32 {
    tokens::argb(0xFFFFFF, alpha)
}

pub(super) fn clamp_window_pos(x: i32, y: i32, w: i32, h: i32, mon: [i32; 4]) -> (i32, i32) {
    let cx = x.clamp(mon[0], (mon[2] - w).max(mon[0]));
    let cy = y.clamp(mon[1], (mon[3] - h).max(mon[1]));
    (cx, cy)
}

pub(super) unsafe fn set_cursor_hand(hand: bool) {
    SetCursor(LoadCursorW(ptr::null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
}

pub(super) unsafe fn track_leave(h: HWND) {
    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
    let _ = TrackMouseEvent(&mut tme);
}
