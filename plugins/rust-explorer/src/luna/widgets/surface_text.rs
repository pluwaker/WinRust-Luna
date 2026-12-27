//! Rounded PBGRA photo blitting, DirectWrite text (with GDI+ fallback), and edit-mode overlay drawing.
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use winrust_common::luna::tokens;
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::*}};

use super::surface::{Canvas, PX_PARGB, Palette, add_round_rect};

impl Canvas {
    pub(crate) fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, argb: u32) {
        unsafe {
            self.with_graphics(|g| {
                let mut pen: *mut GpPen = ptr::null_mut();
                if GdipCreatePen1(argb, stroke.max(1.0), UnitPixel, &mut pen) == 0 && !pen.is_null() {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipDrawLine(g, pen, x1, y1, x2, y2);
                    GdipDeletePen(pen);
                }
            });
        }
    }

    pub(crate) fn draw_polyline(&self, pts: &[PointF], stroke: f32, argb: u32) {
        if pts.len() < 2 { return; }
        unsafe {
            self.with_graphics(|g| {
                let mut pen: *mut GpPen = ptr::null_mut();
                if GdipCreatePen1(argb, stroke.max(1.0), UnitPixel, &mut pen) == 0 && !pen.is_null() {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
                    GdipDeletePen(pen);
                }
            });
        }
    }

    /// Blits a premultiplied BGRA buffer clipped to a rounded widget card rectangle.
    pub(crate) fn draw_pbgra_rounded(&self, bgra: &[u8], bw: i32, bh: i32, radius_dip: i32) {
        if bw <= 0 || bh <= 0 || bgra.len() < (bw as usize * bh as usize * 4) { return; }
        let rad = self.px(radius_dip) as f32;
        unsafe {
            self.with_graphics(|g| {
                let mut clip: *mut GpPath = ptr::null_mut();
                let mut src: *mut GpBitmap = ptr::null_mut();
                if GdipCreatePath(FillModeAlternate, &mut clip) == 0 && !clip.is_null() {
                    add_round_rect(clip, 0.0, 0.0, self.w as f32, self.h as f32, rad);
                    GdipSetClipPath(g, clip, CombineModeReplace);
                    if GdipCreateBitmapFromScan0(bw, bh, bw * 4, PX_PARGB, bgra.as_ptr() as *mut u8, &mut src) == 0 && !src.is_null() {
                        GdipDrawImageRectI(g, src as *mut GpImage, 0, 0, self.w, self.h);
                        GdipDisposeImage(src as *mut GpImage);
                    }
                    GdipResetClip(g);
                    GdipDeletePath(clip);
                }
            });
        }
    }

    /// Composites a premultiplied BGRA `Canvas` onto `self` at `(dx, dy)` using GDI+ source-over.
    pub(crate) fn blit_canvas(&self, src: &Canvas, dx: i32, dy: i32) {
        if src.w <= 0 || src.h <= 0 { return; }
        unsafe {
            self.with_graphics(|g| {
                let mut gp: *mut GpBitmap = ptr::null_mut();
                if GdipCreateBitmapFromScan0(src.w, src.h, src.w * 4, PX_PARGB, src.bits.cast::<u8>(), &mut gp) == 0 && !gp.is_null() {
                    GdipDrawImageRectI(g, gp as *mut GpImage, dx, dy, src.w, src.h);
                    GdipDisposeImage(gp as *mut GpImage);
                }
            });
        }
    }

    pub(crate) fn fill_poly(&self, pts: &[PointF], argb: u32) {
        if pts.len() < 3 { return; }
        unsafe {
            self.with_graphics(|g| {
                let mut br: *mut GpSolidFill = ptr::null_mut();
                if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() {
                    GdipFillPolygon(g, br as *mut GpBrush, pts.as_ptr(), pts.len() as i32, FillModeAlternate);
                    GdipDeleteBrush(br as *mut GpBrush);
                }
            });
        }
    }

    pub(crate) fn measure_text_width(&self, text: &str, px: i32, weight: i32) -> i32 {
        if text.is_empty() { return 0; }
        let face = winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string());
        let wide_face = crate::w(&face);
        let wide_txt = crate::w(text);
        let len = wide_txt.len().saturating_sub(1) as i32;
        if len <= 0 { return 0; }
        unsafe {
            let font = CreateFontW(
                -px.max(8), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32,
                wide_face.as_ptr(),
            );
            let old = SelectObject(self.dc, font as HGDIOBJ);
            let mut sz = windows_sys::Win32::Foundation::SIZE::default();
            let ok = GetTextExtentPoint32W(self.dc, wide_txt.as_ptr(), len, &mut sz) != 0;
            SelectObject(self.dc, old);
            if !font.is_null() { DeleteObject(font as HGDIOBJ); }
            if ok { sz.cx.max(0) } else { (text.chars().count() as i32 * px) / 2 }
        }
    }

    pub(crate) fn draw_text(&self, text: &str, r: RECT, px: i32, weight: i32, rgb: u32, flags: u32) {
        if text.is_empty() || r.right <= r.left || r.bottom <= r.top { return; }
        let face = winrust_common::style::custom_ui_font().unwrap_or_else(|| crate::ui::ui_face().to_string());
        let wide = crate::w(&face);
        unsafe {
            GdiFlush();
            let font = CreateFontW(
                -px.max(8), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32,
                wide.as_ptr(),
            );
            let old = SelectObject(self.dc, font as HGDIOBJ);
            let ok = {
                let _pm = winrust_common::dwrite::premultiplied_scope(true);
                winrust_common::dwrite::draw_text(self.dc, text, r, tokens::colorref(rgb), flags | DT_NOPREFIX)
            };
            SelectObject(self.dc, old);
            if !font.is_null() { DeleteObject(font as HGDIOBJ); }
            if !ok {
                GdiFlush();
                self.draw_text_gp(text, r, &face, px as f32, weight >= 600, tokens::argb(rgb, 255), flags);
            }
        }
    }

    unsafe fn draw_text_gp(&self, text: &str, r: RECT, face: &str, px: f32, bold: bool, argb: u32, flags: u32) {
        self.with_graphics(|g| {
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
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
            if !font.is_null() {
                let mut fmt: *mut GpStringFormat = ptr::null_mut();
                let mut br: *mut GpSolidFill = ptr::null_mut();
                if GdipCreateStringFormat(0, 0, &mut fmt) == 0 && !fmt.is_null()
                    && GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null()
                {
                    let align = if flags & DT_CENTER != 0 { StringAlignmentCenter } else if flags & DT_RIGHT != 0 { StringAlignmentFar } else { StringAlignmentNear };
                    let v_align = if flags & DT_VCENTER != 0 { StringAlignmentCenter } else if flags & DT_BOTTOM != 0 { StringAlignmentFar } else { StringAlignmentNear };
                    GdipSetStringFormatAlign(fmt, align);
                    GdipSetStringFormatLineAlign(fmt, v_align);
                    GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                    if flags & DT_SINGLELINE != 0 { GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap); }
                    let rf = RectF { X: r.left as f32, Y: r.top as f32, Width: (r.right - r.left).max(1) as f32, Height: (r.bottom - r.top).max(1) as f32 };
                    GdipDrawString(g, crate::w(text).as_ptr(), -1, font, &rf, fmt, br as *mut GpBrush);
                }
                if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
                if !fmt.is_null() { GdipDeleteStringFormat(fmt); }
                GdipDeleteFont(font);
            }
            if !fam.is_null() { GdipDeleteFontFamily(fam); }
        });
    }

    pub(crate) fn draw_edit_overlay(&self, pal: &Palette, selected: bool, forbidden: bool) {
        let stroke = self.px(2).max(2) as f32;
        let rad = self.px(tokens::WIDGET_RADIUS) as f32;
        let color = if forbidden {
            tokens::argb(pal.danger, 240)
        } else if selected {
            tokens::argb(pal.accent, 255)
        } else {
            tokens::argb(0xFFFFFF, 96)
        };
        self.stroke_round_rect(stroke * 0.5, stroke * 0.5, (self.w as f32 - stroke).max(1.0), (self.h as f32 - stroke).max(1.0), rad, stroke, color);
        if selected && !forbidden {
            let hr = self.px(5).max(4) as f32;
            let ins = self.px(12).max(8) as f32;
            for (hx, hy) in [(ins, ins), (self.w as f32 - ins, ins), (ins, self.h as f32 - ins), (self.w as f32 - ins, self.h as f32 - ins)] {
                self.fill_circle(hx, hy, hr, tokens::argb(pal.accent, 255));
                self.fill_circle(hx, hy, hr * 0.45, tokens::argb(pal.on_accent, 255));
            }
        }
        if forbidden {
            let (cx, cy, s) = (self.w as f32 * 0.5, self.h as f32 * 0.5, self.px(18).max(12) as f32);
            self.fill_circle(cx, cy, s * 1.25, tokens::argb(pal.danger, 210));
            self.draw_line(cx - s * 0.55, cy - s * 0.55, cx + s * 0.55, cy + s * 0.55, stroke, tokens::argb(0xFFFFFF, 255));
            self.draw_line(cx + s * 0.55, cy - s * 0.55, cx - s * 0.55, cy + s * 0.55, stroke, tokens::argb(0xFFFFFF, 255));
        }
    }
}
