//! topbar: Luna M1 top-right status capsule (`topbar_luna_status`).
//! Layered per-pixel alpha pill showing network/volume indicator, live keyboard layout code, and local `HH:MM` clock.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath;

const CLASS: &str = "topbar_luna_status";
const RIM_ALPHA: u8 = 46; // ~18% white
const G_WIFI: &str = "\u{E701}";
const G_CABLE: &str = "\u{E839}";
const G_OFFLINE: &str = "\u{F384}";
const G_VOL: &str = "\u{E767}";
const G_MUTE: &str = "\u{E74F}";

#[derive(Clone, PartialEq, Eq)]
struct SnapKey { mon: [i32; 4], dpi: u32, net: u8, vol_pct: i32, muted: bool, lang: String, time: String }

struct CapsuleState {
    hwnd: HWND,
    registered: bool,
    visible: bool,
    buf: FrameBuf,
    font_dpi: u32,
    f_text: HFONT,
    f_icon: HFONT,
    last: Option<SnapKey>,
}

impl CapsuleState {
    const fn new() -> Self {
        Self { hwnd: null_mut(), registered: false, visible: false, buf: FrameBuf::EMPTY, font_dpi: 0, f_text: null_mut(), f_icon: null_mut(), last: None }
    }
    unsafe fn drop_fonts(&mut self) {
        if !self.f_text.is_null() { DeleteObject(self.f_text); self.f_text = null_mut(); }
        if !self.f_icon.is_null() { DeleteObject(self.f_icon); self.f_icon = null_mut(); }
        self.font_dpi = 0;
    }
}

thread_local! {
    static STATE: RefCell<CapsuleState> = const { RefCell::new(CapsuleState::new()) };
}

unsafe extern "system" fn capsule_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE { MA_NOACTIVATE as LRESULT } else { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn net_code() -> u8 {
    match status::net() { Link::Wifi(_) => 1, Link::NoInternet(_) => 2, Link::Cable => 3, Link::Offline => 4 }
}

fn net_glyph(code: u8) -> &'static str {
    match code { 1 => G_WIFI, 3 => G_CABLE, _ => G_OFFLINE }
}

fn vol_label(pct: i32, muted: bool) -> String {
    if muted { "—".into() } else if pct >= 0 { format!("{pct}%") } else { "--".into() }
}

fn capsule_width_dip(vol_text: &str, lang: &str) -> i32 {
    let lang_chars = lang.chars().count().clamp(1, 5) as i32;
    let vol_chars = vol_text.chars().count().clamp(1, 4) as i32;
    (138 + lang_chars * 8 + vol_chars * 6).clamp(164, 248)
}

unsafe fn read_snap() -> SnapKey {
    let (vol_pct, muted) = VOL.get();
    let raw = LANG_LABEL.with_borrow(|s| s.trim().to_string());
    let lang = if raw.is_empty() || raw == "—" { "EN".into() } else { raw };
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    SnapKey { mon: barmon::rect(), dpi: super::dpi(), net: net_code(), vol_pct, muted, lang, time: format!("{:02}:{:02}", t.wHour, t.wMinute) }
}

unsafe fn ensure_fonts(s: &mut CapsuleState, dpi: u32) {
    if !s.f_text.is_null() && !s.f_icon.is_null() && s.font_dpi == dpi { return; }
    s.drop_fonts();
    let (face, gface) = (wide(winrust_common::style::sans_face()), wide(winrust_common::style::icon_face()));
    s.f_text = CreateFontW(-layout::dip_to_px(13, dpi).max(1), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    s.f_icon = CreateFontW(-layout::dip_to_px(14, dpi).max(1), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, gface.as_ptr());
    s.font_dpi = dpi;
}

unsafe fn ensure_window() -> HWND {
    STATE.with_borrow_mut(|s| {
        if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 { return s.hwnd; }
        let (hi, cls) = (GetModuleHandleW(null()), wide(CLASS));
        if !s.registered {
            let wc = WNDCLASSW { lpfnWndProc: Some(capsule_proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() };
            RegisterClassW(&wc);
            s.registered = true;
        }
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        s.hwnd = CreateWindowExW(ex, cls.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null());
        s.visible = false;
        s.last = None;
        s.hwnd
    })
}

unsafe fn draw_pill(dc: HDC, w: i32, h: i32, dpi: u32) {
    let rim_w = layout::dip_to_px(1, dpi).max(1) as f32;
    let half = rim_w * 0.5;
    let (pw, ph) = ((w as f32 - rim_w).max(1.0), (h as f32 - rim_w).max(1.0));
    let d = ph.min(pw);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let br = CreateSolidBrush(tokens::colorref(tokens::MENU_BG));
        let (ob, op) = (SelectObject(dc, br), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, 0, 0, w, h, h, h);
        SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(br);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, half, half, d, d, 90.0, 180.0);
    GdipAddPathArc(path, half + pw - d, half, d, d, 270.0, 180.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(tokens::argb(tokens::MENU_BG, tokens::MENU_ALPHA), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(tokens::argb(0xFF_FFFF, RIM_ALPHA), rim_w, UnitPixel, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

unsafe fn draw_item(dc: HDC, font: HFONT, text: &str, left: i32, right: i32, h: i32, flags: u32) {
    SelectObject(dc, font);
    let r = RECT { left, top: 0, right: right.max(left), bottom: h };
    winrust_common::dwrite::draw_text(dc, text, r, tokens::colorref(tokens::FG), flags | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

unsafe fn render(hwnd: HWND, snap: &SnapKey) {
    let vol_text = vol_label(snap.vol_pct, snap.muted);
    let [l, t, r, b] = layout::status_capsule_rect(snap.mon, snap.dpi, capsule_width_dip(&vol_text, &snap.lang));
    let (w, h) = ((r - l).max(2), (b - t).max(2));
    let screen = GetDC(null_mut());
    if screen.is_null() { return; }
    let (dc, bits, f_text, f_icon) = STATE.with_borrow_mut(|s| {
        ensure_fonts(s, snap.dpi);
        let slot = Cell::new(s.buf);
        let (dc, bits) = paint::frame_buffer(&slot, screen, w, h, true);
        s.buf = slot.get();
        (dc, bits, s.f_text, s.f_icon)
    });
    if dc.is_null() || bits.is_null() { ReleaseDC(null_mut(), screen); return; }
    std::slice::from_raw_parts_mut(bits, (w * h) as usize).fill(0);
    draw_pill(dc, w, h, snap.dpi);
    GdiFlush();

    let _pm = winrust_common::dwrite::premultiplied_scope(true);
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::dwrite::begin_text_frame(dc, w, h);
    let (pad, gap, icon_w) = (layout::dip_to_px(14, snap.dpi), layout::dip_to_px(8, snap.dpi), layout::dip_to_px(18, snap.dpi));
    let mut x = pad;
    draw_item(dc, f_icon, net_glyph(snap.net), x, x + icon_w, h, DT_CENTER);
    x += icon_w + gap;
    draw_item(dc, f_icon, if snap.muted || snap.vol_pct == 0 { G_MUTE } else { G_VOL }, x, x + icon_w, h, DT_CENTER);
    x += icon_w + layout::dip_to_px(4, snap.dpi);
    let vol_w = layout::dip_to_px(32, snap.dpi);
    draw_item(dc, f_text, &vol_text, x, x + vol_w, h, DT_LEFT);
    x += vol_w + gap;
    let clock_left = (w - pad - layout::dip_to_px(46, snap.dpi)).max(x);
    draw_item(dc, f_text, &snap.lang, x, (clock_left - gap).max(x), h, DT_CENTER);
    draw_item(dc, f_text, &snap.time, clock_left, w - pad, h, DT_RIGHT);
    winrust_common::dwrite::finish_text_frame();
    GdiFlush();

    let (dst, size, src) = (POINT { x: l, y: t }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    ReleaseDC(null_mut(), screen);
    SetWindowPos(hwnd, HWND_TOPMOST, l, t, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
    STATE.with_borrow_mut(|s| { s.visible = true; s.last = Some(snap.clone()); });
}

pub(super) unsafe fn sync(active: bool, hidden: bool) {
    if !active { destroy(); return; }
    let hwnd = ensure_window();
    if hwnd.is_null() { return; }
    if hidden {
        ShowWindow(hwnd, SW_HIDE);
        STATE.with_borrow_mut(|s| s.visible = false);
        return;
    }
    let snap = read_snap();
    render(hwnd, &snap);
}

pub(super) unsafe fn sync_visibility(active: bool, hidden: bool) {
    if !active { destroy(); return; }
    if hidden {
        STATE.with_borrow_mut(|s| {
            if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 && s.visible {
                ShowWindow(s.hwnd, SW_HIDE);
                s.visible = false;
            }
        });
    } else {
        sync(true, false);
    }
}

pub(super) unsafe fn refresh() {
    let hwnd = ensure_window();
    if hwnd.is_null() { return; }
    let snap = read_snap();
    if STATE.with_borrow(|s| !s.visible || s.last.as_ref() != Some(&snap)) {
        render(hwnd, &snap);
    }
}

pub(super) unsafe fn destroy() {
    STATE.with_borrow_mut(|s| {
        if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 { DestroyWindow(s.hwnd); }
        s.hwnd = null_mut();
        s.visible = false;
        s.last = None;
        s.buf.release();
        s.buf = FrameBuf::EMPTY;
        s.drop_fonts();
    });
}
