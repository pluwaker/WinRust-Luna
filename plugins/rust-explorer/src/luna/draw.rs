//! Luna clock card formatting, dirty tracking, and GDI+ / DirectWrite layered surface rendering.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr};
use winrust_common::luna::{layout::dip_to_px, tokens};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE, SYSTEMTIME},
    Globalization::GetDateFormatW,
    Graphics::{
        Gdi::*,
        GdiPlus::*,
    },
    UI::WindowsAndMessaging::{GetWindowRect, ULW_ALPHA, UpdateLayeredWindow},
};

const PX_PARGB: i32 = 0x000E_200B; // PixelFormat32bppPARGB
const DATE_SHORTDATE: u32 = 1;
const LOCALE_USER_DEFAULT: u32 = 0x0400;
const RIM_ALPHA: u8 = 46; // 18% white hairline

/// Minute-resolution identity of the clock face. Used to skip idle repaints.
pub(super) type ClockKey = (u16, u16, u16, u16, u16);

pub(super) fn clock_key(t: &SYSTEMTIME) -> ClockKey {
    (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

pub(super) fn format_time(hour: u16, minute: u16) -> String {
    format!("{hour:02}:{minute:02}")
}

pub(super) fn needs_repaint(last: Option<ClockKey>, next: ClockKey, force: bool) -> bool {
    force || last != Some(next)
}

/// Milliseconds until just past the next minute boundary (100 ms cushion avoids early rollover wakeups).
pub(super) fn next_minute_delay_ms(second: u16, millisecond: u16) -> u32 {
    let sec = second.min(59) as u32;
    let ms = millisecond.min(999) as u32;
    let remaining = (60_000u32).saturating_sub(sec * 1_000 + ms);
    remaining.saturating_add(100).clamp(250, 60_200)
}

pub(super) fn rim_argb() -> u32 {
    tokens::argb(0xFFFFFF, RIM_ALPHA)
}

/// Formats `t` using the given Win32 locale's short date pattern (ISO fallback if formatting fails).
pub(super) fn format_date(t: &SYSTEMTIME, locale: u32) -> String {
    let mut buf = [0u16; 48];
    let n = unsafe { GetDateFormatW(locale, DATE_SHORTDATE, t, ptr::null(), buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        let len = (n as usize - 1).min(buf.len());
        String::from_utf16_lossy(&buf[..len])
    } else {
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
}

unsafe fn draw_card_surface(bits: *mut u32, w: i32, h: i32, dpi: u32) {
    let mut bmp: *mut GpBitmap = ptr::null_mut();
    if GdipCreateBitmapFromScan0(w, h, w * 4, PX_PARGB, bits as *mut u8, &mut bmp) != 0 || bmp.is_null() {
        return;
    }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let stroke = dip_to_px(1, dpi).max(1) as f32;
        let half = stroke * 0.5;
        let (x, y) = (half, half);
        let rw = (w as f32 - stroke).max(1.0);
        let rh = (h as f32 - stroke).max(1.0);
        let rad = (dip_to_px(tokens::WIDGET_RADIUS, dpi) as f32).min(rw * 0.5).min(rh * 0.5);
        let mut path: *mut GpPath = ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
            if rad > 0.5 {
                let d = rad * 2.0;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + rw - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + rw - d, y + rh - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + rh - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
            } else {
                GdipAddPathRectangle(path, x, y, rw, rh);
            }
            let mut br: *mut GpSolidFill = ptr::null_mut();
            let fill = tokens::argb(tokens::CARD_BG, tokens::CARD_ALPHA);
            if GdipCreateSolidFill(fill, &mut br) == 0 && !br.is_null() {
                GdipFillPath(g, br as *mut GpBrush, path);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            let mut pen: *mut GpPen = ptr::null_mut();
            if GdipCreatePen1(rim_argb(), stroke, UnitPixel, &mut pen) == 0 && !pen.is_null() {
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
    }
    GdipDisposeImage(bmp as *mut GpImage);
}

unsafe fn make_font(face: &str, px: i32, weight: i32) -> HFONT {
    let wide = crate::w(face);
    CreateFontW(
        -px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32,
        wide.as_ptr(),
    )
}

unsafe fn draw_text_gp_fallback(bits: *mut u32, w: i32, h: i32, text: &str, r: RECT, face: &str, px: f32, bold: bool, argb: u32) {
    let mut bmp: *mut GpBitmap = ptr::null_mut();
    if GdipCreateBitmapFromScan0(w, h, w * 4, PX_PARGB, bits as *mut u8, &mut bmp) != 0 || bmp.is_null() { return; }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        let mut fam: *mut GpFontFamily = ptr::null_mut();
        let mut font: *mut GpFont = ptr::null_mut();
        let style = if bold { FontStyleBold } else { FontStyleRegular };
        for cand in [face, "Segoe UI"] {
            if GdipCreateFontFamilyFromName(crate::w(cand).as_ptr(), ptr::null_mut(), &mut fam) == 0 && !fam.is_null() {
                if GdipCreateFont(fam, px, style, UnitPixel, &mut font) == 0 && !font.is_null() { break; }
                GdipDeleteFontFamily(fam);
                fam = ptr::null_mut();
            }
        }
        if !font.is_null() {
            let mut fmt: *mut GpStringFormat = ptr::null_mut();
            let mut br: *mut GpSolidFill = ptr::null_mut();
            if GdipCreateStringFormat(0, 0, &mut fmt) == 0 && !fmt.is_null()
                && GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null()
            {
                GdipSetStringFormatAlign(fmt, StringAlignmentCenter);
                GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
                GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap);
                let rf = RectF { X: r.left as f32, Y: r.top as f32, Width: (r.right - r.left).max(1) as f32, Height: (r.bottom - r.top).max(1) as f32 };
                let wide = crate::w(text);
                GdipDrawString(g, wide.as_ptr(), -1, font, &rf, fmt, br as *mut GpBrush);
            }
            if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
            if !fmt.is_null() { GdipDeleteStringFormat(fmt); }
            GdipDeleteFont(font);
        }
        if !fam.is_null() { GdipDeleteFontFamily(fam); }
        GdipDeleteGraphics(g);
    }
    GdipDisposeImage(bmp as *mut GpImage);
}

unsafe fn draw_labels(dc: HDC, bits: *mut u32, w: i32, h: i32, dpi: u32, t: &SYSTEMTIME) {
    let time_str = format_time(t.wHour, t.wMinute);
    let date_str = format_date(t, LOCALE_USER_DEFAULT);
    let face = winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string());
    let time_px = dip_to_px(54, dpi).min((h * 44) / 100).max(20);
    let date_px = dip_to_px(15, dpi).min((h * 14) / 100).max(11);
    let pad_x = dip_to_px(16, dpi).min(w / 8);
    let gap = dip_to_px(4, dpi).max(2);

    let time_font = make_font(&face, time_px, 600);
    let date_font = make_font(&face, date_px, 400);
    let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;

    let (ok_time, ok_date, time_r, date_r) = {
        let _pm = winrust_common::dwrite::premultiplied_scope(true);
        let old = SelectObject(dc, time_font as HGDIOBJ);
        let th = winrust_common::dwrite::measure_text(dc, &time_str, 0, flags).1.clamp(time_px, (h * 60) / 100);
        SelectObject(dc, date_font as HGDIOBJ);
        let dh = winrust_common::dwrite::measure_text(dc, &date_str, 0, flags).1.clamp(date_px, (h * 28) / 100);
        let top = ((h - (th + gap + dh)) / 2).max(0);
        let time_r = RECT { left: pad_x, top, right: (w - pad_x).max(pad_x + 1), bottom: top + th };
        let date_r = RECT { left: pad_x, top: top + th + gap, right: (w - pad_x).max(pad_x + 1), bottom: top + th + gap + dh };
        SelectObject(dc, time_font as HGDIOBJ);
        let ok_time = winrust_common::dwrite::draw_text(dc, &time_str, time_r, tokens::colorref(tokens::FG), flags);
        SelectObject(dc, date_font as HGDIOBJ);
        let ok_date = winrust_common::dwrite::draw_text(dc, &date_str, date_r, tokens::colorref(tokens::MUTED), flags);
        SelectObject(dc, old);
        (ok_time, ok_date, time_r, date_r)
    };
    if !ok_time || !ok_date {
        GdiFlush();
        if !ok_time { draw_text_gp_fallback(bits, w, h, &time_str, time_r, &face, time_px as f32, true, tokens::argb(tokens::FG, 255)); }
        if !ok_date { draw_text_gp_fallback(bits, w, h, &date_str, date_r, &face, date_px as f32, false, tokens::argb(tokens::MUTED, 255)); }
    }
    if !time_font.is_null() { DeleteObject(time_font as HGDIOBJ); }
    if !date_font.is_null() { DeleteObject(date_font as HGDIOBJ); }
}

/// Paints the entire Luna clock card into a 32-bit premultiplied DIB and commits it with `UpdateLayeredWindow`.
pub(super) unsafe fn paint_card(h: HWND, w: i32, h_px: i32, dpi: u32, t: &SYSTEMTIME) {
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
        draw_card_surface(bits as *mut u32, w, h_px, dpi);
        GdiFlush();
        draw_labels(mdc, bits as *mut u32, w, h_px, dpi, t);
        let mut wr = RECT::default();
        GetWindowRect(h, &mut wr);
        let mut pt_dst = POINT { x: wr.left, y: wr.top };
        let size = SIZE { cx: w, cy: h_px };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        #[allow(clippy::unnecessary_mut_passed)]
        UpdateLayeredWindow(h, ptr::null_mut(), &mut pt_dst, &size, mdc, &pt_src, 0, &blend, ULW_ALPHA);
        SelectObject(mdc, old);
        DeleteDC(mdc);
    }
    DeleteObject(bmp as HGDIOBJ);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: year, wMonth: month, wDayOfWeek: 0, wDay: day, wHour: hour, wMinute: minute, wSecond: second, wMilliseconds: 0 }
    }

    #[test]
    fn format_time_pads_hours_and_minutes() {
        assert_eq!(format_time(0, 0), "00:00");
        assert_eq!(format_time(7, 5), "07:05");
        assert_eq!(format_time(23, 59), "23:59");
    }

    #[test]
    fn format_date_produces_localized_short_date() {
        let dec = st(2026, 12, 27, 14, 30, 0);
        let en = format_date(&dec, 0x0409);
        let ru = format_date(&dec, 0x0419);
        assert!(en.contains("2026") && en.contains("27") && en.contains("12"), "en={en}");
        assert!(ru.contains("2026") && ru.contains("27") && ru.contains("12"), "ru={ru}");
        let next = st(2027, 1, 1, 0, 0, 0);
        assert_ne!(en, format_date(&next, 0x0409));
    }

    #[test]
    fn needs_repaint_tracks_minute_key_and_force_flag() {
        let k1 = clock_key(&st(2026, 12, 27, 14, 30, 0));
        let k1_later_sec = clock_key(&st(2026, 12, 27, 14, 30, 45));
        let k2_min = clock_key(&st(2026, 12, 27, 14, 31, 0));
        let k3_day = clock_key(&st(2026, 12, 28, 14, 31, 0));

        assert!(needs_repaint(None, k1, false));
        assert!(!needs_repaint(Some(k1), k1_later_sec, false));
        assert!(needs_repaint(Some(k1), k1_later_sec, true));
        assert!(needs_repaint(Some(k1), k2_min, false));
        assert!(needs_repaint(Some(k2_min), k3_day, false));
    }

    #[test]
    fn next_minute_delay_targets_minute_boundary() {
        assert_eq!(next_minute_delay_ms(0, 0), 60_100);
        assert_eq!(next_minute_delay_ms(59, 0), 1_100);
        assert_eq!(next_minute_delay_ms(59, 950), 250);
        assert_eq!(next_minute_delay_ms(30, 500), 29_600);
    }

    #[test]
    fn rim_argb_is_white_at_18_percent_alpha() {
        assert_eq!(rim_argb(), 0x2EFF_FFFF);
    }
}
