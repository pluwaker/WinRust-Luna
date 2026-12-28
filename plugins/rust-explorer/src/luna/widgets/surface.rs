//! Shared layered DIB + GDI+ vector primitives, transparency fallback, and high-contrast palette.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::Cell, ffi::c_void, mem::size_of, ptr, time::{Duration, Instant}};
use winrust_common::luna::{layout::dip_to_px, presets, tokens};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::{Dwm::DwmIsCompositionEnabled, Gdi::*, GdiPlus::*},
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{GetWindowRect, SPI_GETHIGHCONTRAST, SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow},
    },
};

pub(crate) const PX_PARGB: i32 = 0x000E_200B; // PixelFormat32bppPARGB
const RIM_ALPHA: u8 = 46; // 18% white hairline
const THEME_CACHE_TTL: Duration = Duration::from_secs(2);

thread_local! {
    static HC_CACHE: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
    static TRANS_CACHE: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
}

fn cached_bool(slot: &'static std::thread::LocalKey<Cell<Option<(Instant, bool)>>>, probe: impl FnOnce() -> bool) -> bool {
    let now = Instant::now();
    if let Some((at, val)) = slot.with(Cell::get) {
        if now.saturating_duration_since(at) < THEME_CACHE_TTL { return val; }
    }
    let val = probe();
    slot.with(|c| c.set(Some((now, val))));
    val
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Palette {
    pub bg_argb: u32,
    pub rim_argb: u32,
    #[allow(dead_code)]
    pub tile_argb: u32,
    pub fg: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub today: u32,
    #[allow(dead_code)]
    pub success: u32,
    pub danger: u32,
}

fn colorref_to_rgb(c: u32) -> u32 {
    ((c & 0xFF) << 16) | (((c >> 8) & 0xFF) << 8) | ((c >> 16) & 0xFF)
}

pub(crate) fn is_high_contrast() -> bool {
    cached_bool(&HC_CACHE, || {
        let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        let ok = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&mut hc as *mut HIGHCONTRASTW).cast(), 0) };
        ok != 0 && (hc.dwFlags & HCF_HIGHCONTRASTON) != 0
    })
}

pub(crate) fn is_transparency_enabled() -> bool {
    cached_bool(&TRANS_CACHE, || {
        let mut dwm: i32 = 1;
        let _ = unsafe { DwmIsCompositionEnabled(&mut dwm) };
        if dwm == 0 { return false; }
        let sub = crate::w(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let val = crate::w("EnableTransparency");
        let mut data: u32 = 1;
        let mut sz = size_of::<u32>() as u32;
        let err = unsafe { RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, ptr::null_mut(), (&mut data as *mut u32).cast(), &mut sz) };
        err != 0 || data != 0
    })
}

impl Palette {
    pub(crate) fn from_profile(profile_id: &str) -> Self {
        if is_high_contrast() {
            let bg = unsafe { colorref_to_rgb(GetSysColor(COLOR_WINDOW)) };
            let fg = unsafe { colorref_to_rgb(GetSysColor(COLOR_WINDOWTEXT)) };
            let hi = unsafe { colorref_to_rgb(GetSysColor(COLOR_HIGHLIGHT)) };
            let hi_fg = unsafe { colorref_to_rgb(GetSysColor(COLOR_HIGHLIGHTTEXT)) };
            let frame = unsafe { colorref_to_rgb(GetSysColor(COLOR_WINDOWFRAME)) };
            return Self {
                bg_argb: tokens::argb(bg, 255),
                rim_argb: tokens::argb(frame, 255),
                tile_argb: tokens::argb(bg, 255),
                fg, muted: fg, accent: hi, on_accent: hi_fg, today: hi, success: hi, danger: 0xFF453A,
            };
        }
        let accent = match profile_id.trim() {
            "pulse" => presets::PULSE_ACCENT,
            _ => presets::preset_accent(profile_id),
        };
        let glass = is_transparency_enabled();
        Self {
            bg_argb: if glass { tokens::argb(tokens::CARD_BG, tokens::CARD_ALPHA) } else { tokens::argb(tokens::OPAQUE_BG, 255) },
            rim_argb: if glass { tokens::argb(0xFFFFFF, RIM_ALPHA) } else { tokens::argb(0xFFFFFF, 64) },
            tile_argb: tokens::argb(0xFFFFFF, 22),
            fg: tokens::FG, muted: tokens::MUTED, accent, on_accent: tokens::ON_ACCENT,
            today: tokens::TODAY, success: tokens::SUCCESS, danger: 0xFF5A52,
        }
    }
}

pub(super) unsafe fn add_round_rect(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let rad = r.max(0.0).min(w * 0.5).min(h * 0.5);
    if rad > 0.5 {
        let d = rad * 2.0;
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    } else {
        GdipAddPathRectangle(path, x, y, w, h);
    }
}

pub(crate) struct Canvas {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub bits: *mut u32,
    pub w: i32,
    pub h: i32,
    pub dpi: u32,
    pub screen_pos: Option<(i32, i32)>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() {
                if !self.old.is_null() { SelectObject(self.dc, self.old); }
                DeleteDC(self.dc);
            }
            if !self.bmp.is_null() { DeleteObject(self.bmp as HGDIOBJ); }
        }
    }
}

impl Canvas {
    pub(crate) fn new(w: i32, h: i32, dpi: u32) -> Option<Self> {
        if w <= 0 || h <= 0 { return None; }
        unsafe {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = ptr::null_mut();
            let bmp = CreateDIBSection(ptr::null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() { return None; }
            ptr::write_bytes(bits.cast::<u32>(), 0, (w * h) as usize);
            let screen = GetDC(ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(ptr::null_mut(), screen);
            if dc.is_null() { DeleteObject(bmp as HGDIOBJ); return None; }
            let old = SelectObject(dc, bmp as HGDIOBJ);
            Some(Self { dc, bmp, old, bits: bits.cast::<u32>(), w, h, dpi: dpi.max(96), screen_pos: None })
        }
    }

    pub(crate) fn set_screen_pos(&mut self, x: i32, y: i32) { self.screen_pos = Some((x, y)); }

    pub(crate) fn px(&self, dip: i32) -> i32 { dip_to_px(dip, self.dpi) }

    pub(crate) unsafe fn with_graphics(&self, f: impl FnOnce(*mut GpGraphics)) {
        let mut gp_bmp: *mut GpBitmap = ptr::null_mut();
        if GdipCreateBitmapFromScan0(self.w, self.h, self.w * 4, PX_PARGB, self.bits.cast::<u8>(), &mut gp_bmp) != 0 || gp_bmp.is_null() { return; }
        let mut g: *mut GpGraphics = ptr::null_mut();
        if GdipGetImageGraphicsContext(gp_bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            f(g);
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(gp_bmp as *mut GpImage);
    }

    pub(crate) fn draw_card_bg(&self, pal: &Palette, radius_dip: i32) {
        let stroke = self.px(1).max(1) as f32;
        let rad = self.px(radius_dip) as f32;
        let (rw, rh) = ((self.w as f32 - stroke).max(1.0), (self.h as f32 - stroke).max(1.0));
        let drew_glass = is_transparency_enabled() && !is_high_contrast() && self.screen_pos.is_some_and(|(sx, sy)| unsafe {
            super::backdrop::paint_widget_glass(self.bits, self.w, self.h, sx, sy, rad, super::backdrop::STYLE_GLASS, &winrust_common::luna::glass_lens::LensStyle::widget_glass())
        });
        if !drew_glass {
            self.fill_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, pal.bg_argb);
            self.stroke_round_rect(0.5 * stroke, 0.5 * stroke, rw, rh, rad, stroke, pal.rim_argb);
        }
    }

    pub(crate) fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, argb: u32) {
        unsafe {
            self.with_graphics(|g| {
                let mut path: *mut GpPath = ptr::null_mut();
                if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                    add_round_rect(path, x, y, w, h, r);
                    let mut br: *mut GpSolidFill = ptr::null_mut();
                    if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() {
                        GdipFillPath(g, br as *mut GpBrush, path);
                        GdipDeleteBrush(br as *mut GpBrush);
                    }
                    GdipDeletePath(path);
                }
            });
        }
    }

    pub(crate) fn stroke_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, stroke: f32, argb: u32) {
        unsafe {
            self.with_graphics(|g| {
                let mut path: *mut GpPath = ptr::null_mut();
                if GdipCreatePath(FillModeAlternate, &mut path) == 0 && !path.is_null() {
                    add_round_rect(path, x, y, w, h, r);
                    let mut pen: *mut GpPen = ptr::null_mut();
                    if GdipCreatePen1(argb, stroke.max(1.0), UnitPixel, &mut pen) == 0 && !pen.is_null() {
                        GdipDrawPath(g, pen, path);
                        GdipDeletePen(pen);
                    }
                    GdipDeletePath(path);
                }
            });
        }
    }

    pub(crate) fn fill_circle(&self, cx: f32, cy: f32, r: f32, argb: u32) {
        unsafe {
            self.with_graphics(|g| {
                let mut br: *mut GpSolidFill = ptr::null_mut();
                if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() {
                    GdipFillEllipse(g, br as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
                    GdipDeleteBrush(br as *mut GpBrush);
                }
            });
        }
    }

    pub(crate) fn stroke_arc(&self, cx: f32, cy: f32, r: f32, stroke: f32, start_deg: f32, sweep_deg: f32, argb: u32) {
        if r <= 0.5 || sweep_deg.abs() < 0.5 { return; }
        unsafe {
            self.with_graphics(|g| {
                let mut pen: *mut GpPen = ptr::null_mut();
                if GdipCreatePen1(argb, stroke.max(1.0), UnitPixel, &mut pen) == 0 && !pen.is_null() {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, start_deg, sweep_deg);
                    GdipDeletePen(pen);
                }
            });
        }
    }

    pub(crate) fn commit(&self, hwnd: HWND) {
        if hwnd.is_null() { return; }
        unsafe {
            GdiFlush();
            let mut wr = RECT::default();
            GetWindowRect(hwnd, &mut wr);
            let mut pt_dst = POINT { x: wr.left, y: wr.top };
            let size = SIZE { cx: self.w, cy: self.h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            #[allow(clippy::unnecessary_mut_passed)]
            UpdateLayeredWindow(hwnd, ptr::null_mut(), &mut pt_dst, &size, self.dc, &pt_src, 0, &blend, ULW_ALPHA);
        }
    }
}
