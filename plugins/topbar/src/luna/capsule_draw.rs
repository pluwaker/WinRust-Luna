//! GDI+ and DirectWrite rendering for Luna's top-right status capsule.

use super::hit::{self, CapsuleLayout, HOVER_ALPHA, Slot};
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdipDrawPath, GdipFillEllipse};

const BOTTOM_RADIUS_DIP: i32 = 14;
const RIM_ALPHA: u8 = 46; // ~18% white
const G_WIFI: &str = "\u{E701}";
const G_CABLE: &str = "\u{E839}";
const G_OFFLINE: &str = "\u{F384}";
const G_VOL: &str = "\u{E767}";
const G_MUTE: &str = "\u{E74F}";
const G_BELL: &str = "\u{EA8F}";
const G_BELL_QUIET: &str = "\u{E7ED}";

pub(super) struct DrawData<'a> {
    pub(super) dpi: u32,
    pub(super) top_gap_dip: u8,
    pub(super) screen_pos: (i32, i32),
    pub(super) net: u8,
    pub(super) vol_pct: i32,
    pub(super) muted: bool,
    pub(super) bat_pct: i32,
    pub(super) bat_ac: bool,
    pub(super) lang: &'a str,
    pub(super) unread: usize,
    pub(super) quiet: bool,
    pub(super) time: &'a str,
    pub(super) vol_text: &'a str,
}

unsafe fn round_pill_path(x: f32, y: f32, w: f32, h: f32) -> *mut GpPath {
    let d = h.min(w).max(1.0);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 90.0, 180.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 180.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn notch_path(x: f32, y: f32, w: f32, h: f32, r: f32, close: bool) -> *mut GpPath {
    use windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine;
    let r = r.min(w * 0.5).min(h).max(1.0);
    let d = r * 2.0;
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathLine(path, x, y, x, y + h - r);
    GdipAddPathArc(path, x, y + h - d, d, d, 180.0, -90.0);
    GdipAddPathLine(path, x + r, y + h, x + w - r, y + h);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 90.0, -90.0);
    GdipAddPathLine(path, x + w, y + h - r, x + w, y);
    if close { GdipClosePathFigure(path); }
    path
}

unsafe fn draw_chrome(dc: HDC, w: i32, h: i32, dpi: u32, floating: bool, skip_fill: bool, hover_px: Option<[i32; 4]>, bat: Option<([i32; 4], i32, bool)>, badge_px: Option<(f32, f32, f32)>) {
    let rim_w = layout::dip_to_px(1, dpi).max(1) as f32;
    let half = rim_w * 0.5;
    let rad = layout::dip_to_px(BOTTOM_RADIUS_DIP, dpi) as f32;
    let (pw, ph) = ((w as f32 - rim_w).max(1.0), (h as f32 - if floating { rim_w } else { half }).max(1.0));
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let br = CreateSolidBrush(tokens::colorref(tokens::MENU_BG));
        let (ob, op) = (SelectObject(dc, br), SelectObject(dc, GetStockObject(NULL_PEN)));
        windows_sys::Win32::Graphics::Gdi::Rectangle(dc, 0, 0, w, h);
        SelectObject(dc, ob); SelectObject(dc, op); DeleteObject(br);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    if !skip_fill {
        let fill = if floating { round_pill_path(half, half, pw, ph) } else { notch_path(half, 0.0, pw, ph, rad, true) };
        let mut br: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(tokens::argb(tokens::MENU_BG, tokens::MENU_ALPHA), &mut br);
        GdipFillPath(g, br as *mut GpBrush, fill);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(fill);
    }
    let rim = if floating { round_pill_path(half, half, pw, ph) } else { notch_path(half, 0.0, pw, ph, rad, false) };
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(tokens::argb(0xFF_FFFF, RIM_ALPHA), rim_w, UnitPixel, &mut pen);
    GdipDrawPath(g, pen, rim);
    GdipDeletePen(pen);
    GdipDeletePath(rim);
    if let Some([sl, _, sr, _]) = hover_px {
        let (ix, iy) = (layout::dip_to_px(2, dpi) as f32, layout::dip_to_px(4, dpi) as f32);
        let hw = (sr - sl) as f32 - 2.0 * ix;
        let hh = h as f32 - 2.0 * iy;
        if hw > 2.0 && hh > 2.0 {
            let hp = round_pill_path(sl as f32 + ix, iy, hw, hh);
            let mut hb: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(tokens::argb(0xFF_FFFF, HOVER_ALPHA), &mut hb);
            GdipFillPath(g, hb as *mut GpBrush, hp);
            GdipDeleteBrush(hb as *mut GpBrush);
            GdipDeletePath(hp);
        }
    }
    if let Some(([bl, _, _, _], pct, ac)) = bat {
        let (bw, bh) = (layout::dip_to_px(15, dpi) as f32, layout::dip_to_px(9, dpi) as f32);
        let (bx, by) = ((bl + layout::dip_to_px(6, dpi)) as f32, (h as f32 - bh) * 0.5);
        let bp = round_pill_path(bx, by, bw, bh);
        let col = if ac { tokens::SUCCESS } else if pct <= 15 { tokens::TODAY } else { tokens::FG };
        let mut bp_pen: *mut GpPen = null_mut();
        GdipCreatePen1(tokens::argb(tokens::FG, 190), rim_w, UnitPixel, &mut bp_pen);
        GdipDrawPath(g, bp_pen, bp);
        GdipDeletePen(bp_pen);
        GdipDeletePath(bp);
        let inner_pad = layout::dip_to_px(2, dpi) as f32;
        let fw = ((bw - 2.0 * inner_pad) * pct.clamp(0, 100) as f32 / 100.0).max(inner_pad);
        let fp = round_pill_path(bx + inner_pad, by + inner_pad, fw, (bh - 2.0 * inner_pad).max(1.0));
        let mut fb: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(tokens::argb(col, 255), &mut fb);
        GdipFillPath(g, fb as *mut GpBrush, fp);
        GdipDeleteBrush(fb as *mut GpBrush);
        GdipDeletePath(fp);
        let mut nb: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(tokens::argb(tokens::FG, 190), &mut nb);
        GdipFillEllipse(g, nb as *mut GpBrush, bx + bw + rim_w, (h as f32 - rim_w * 3.0) * 0.5, rim_w * 2.0, rim_w * 3.0);
        GdipDeleteBrush(nb as *mut GpBrush);
    }
    if let Some((cx, cy, d)) = badge_px {
        let mut db: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(tokens::argb(super::accent_rgb(), 255), &mut db);
        GdipFillEllipse(g, db as *mut GpBrush, cx - d * 0.5, cy - d * 0.5, d, d);
        GdipDeleteBrush(db as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

unsafe fn draw_item(dc: HDC, font: HFONT, text: &str, left: i32, right: i32, h: i32, flags: u32) {
    SelectObject(dc, font);
    let r = RECT { left, top: 0, right: right.max(left), bottom: h };
    winrust_common::dwrite::draw_text(dc, text, r, tokens::colorref(tokens::FG), flags | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

pub(super) unsafe fn paint_frame(dc: HDC, bits: *mut u32, w: i32, h: i32, data: &DrawData<'_>, lay: &CapsuleLayout, hover: Option<Slot>, f_text: HFONT, f_icon: HFONT) {
    std::slice::from_raw_parts_mut(bits, (w * h) as usize).fill(0);
    let hover_px = hover.and_then(|sl| lay.slot_px(sl, data.dpi, w, h));
    let bat_px = lay.slot_px(Slot::Bat, data.dpi, w, h).map(|b| (b, data.bat_pct, data.bat_ac));
    let badge_px = if hit::notif_badge_visible(data.unread, data.quiet) {
        lay.slot_px(Slot::Notif, data.dpi, w, h).map(|[nl, _, nr, _]| {
            ((nl + nr) as f32 * 0.5 + layout::dip_to_px(5, data.dpi) as f32, h as f32 * 0.5 - layout::dip_to_px(6, data.dpi) as f32, layout::dip_to_px(6, data.dpi) as f32)
        })
    } else { None };
    let rad = layout::dip_to_px(BOTTOM_RADIUS_DIP, data.dpi) as f32;
    let floating = data.top_gap_dip > 0;
    let glass_ok = unsafe {
        let style = winrust_common::luna::glass_lens::LensStyle::capsule();
        winrust_common::luna::glass_lens::paint_screen_glass(bits, w, h, data.screen_pos.0, data.screen_pos.1, if floating { h as f32 * 0.5 } else { rad }, !floating, &style)
    };
    draw_chrome(dc, w, h, data.dpi, floating, glass_ok, hover_px, bat_px, badge_px);
    GdiFlush();

    let _pm = winrust_common::dwrite::premultiplied_scope(true);
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::dwrite::begin_text_frame(dc, w, h);
    let icon_w = layout::dip_to_px(18, data.dpi);
    for sr in lay.slots() {
        let [sl, _, sr_x, _] = sr.to_px(data.dpi, w, h);
        match sr.slot {
            Slot::Net => draw_item(dc, f_icon, match data.net { 1 => G_WIFI, 3 => G_CABLE, _ => G_OFFLINE }, sl, sr_x, h, DT_CENTER),
            Slot::Vol => {
                let ix = sl + layout::dip_to_px(4, data.dpi);
                draw_item(dc, f_icon, if data.muted || data.vol_pct == 0 { G_MUTE } else { G_VOL }, ix, ix + icon_w, h, DT_CENTER);
                draw_item(dc, f_text, data.vol_text, ix + icon_w + layout::dip_to_px(2, data.dpi), sr_x - layout::dip_to_px(4, data.dpi), h, DT_CENTER);
            }
            Slot::Bat => draw_item(dc, f_text, &format!("{}%", data.bat_pct), sl + layout::dip_to_px(25, data.dpi), sr_x - layout::dip_to_px(4, data.dpi), h, DT_LEFT),
            Slot::Lang => draw_item(dc, f_text, data.lang, sl, sr_x, h, DT_CENTER),
            Slot::Notif => draw_item(dc, f_icon, if data.quiet { G_BELL_QUIET } else { G_BELL }, sl, sr_x, h, DT_CENTER),
            Slot::Clock => draw_item(dc, f_text, data.time, sl, sr_x, h, DT_CENTER),
        }
    }
    winrust_common::dwrite::finish_text_frame();
    GdiFlush();
}
