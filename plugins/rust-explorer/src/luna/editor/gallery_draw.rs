//! GDI+ rendering helpers for the native Luna Widget Gallery (`RxLunaGallery`).
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use winrust_common::{luna::tokens, t};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
};

use super::{
    gallery::{CardBtn, GHit, GalState},
    gallery_meta::{self, Category, GalleryItem},
    session, ui_util,
};

pub(super) unsafe fn paint_gallery(st: &mut GalState, dc: HDC) {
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
        let br = st.builder_rect;
        let (bhov, bdown) = (st.hover == GHit::Builder, st.pressed == GHit::Builder);
        ui_util::fill_round_rect(
            g, br.left as f32, br.top as f32, (br.right - br.left) as f32, (br.bottom - br.top) as f32, sc(8) as f32,
            tokens::argb(tokens::ACCENT, if bdown { 195 } else if bhov { 230 } else { 255 }), 0, 0.0,
        );
        ui_util::draw_text_gp(g, t!("Конструктор…", "Builder…", tw: "建構器…"), br, &face, sc(12) as f32, true, tokens::argb(tokens::ON_ACCENT, 255), StringAlignmentCenter);
        for c in Category::ALL {
            let lbl = c.label();
            let cw = sc(24) + (lbl.chars().count() as i32 * sc(7)).max(sc(42));
            let r = RECT { left: cx, top: cat_y, right: cx + cw, bottom: cat_y + sc(28) };
            let active = c == st.cat;
            let (hov, down) = (st.hover == GHit::Cat(c), st.pressed == GHit::Cat(c));
            let fill = if active {
                tokens::argb(tokens::ACCENT, if down { 195 } else if hov { 230 } else { 255 })
            } else {
                tokens::argb(0xFFFFFF, if down { 52 } else if hov { 36 } else { 18 })
            };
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
                draw_card_buttons(g, item, idx, card, &face, dpi, &mut st.add_btns, st.hover, st.pressed);
            }
            y += card_h + gap;
        }
        st.max_scroll = (st.items.len() as i32 * (card_h + gap) - (h - body_top - pad)).max(0);
        GdipDeleteGraphics(g);
    }
    BitBlt(dc, 0, 0, w, h, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(mbmp as HGDIOBJ);
    DeleteDC(mdc);
}

unsafe fn draw_card_buttons(g: *mut GpGraphics, item: &GalleryItem, idx: usize, card: RECT, face: &str, dpi: u32, out: &mut Vec<CardBtn>, hover: GHit, pressed: GHit) {
    let sc = |d| ui_util::sc(d, dpi);
    let mut bx = card.right - sc(12);
    if item.restore_id.is_some() {
        let bi = out.len();
        let (hov, down) = (hover == GHit::Btn(bi), pressed == GHit::Btn(bi));
        let br = RECT { left: bx - sc(108), top: card.top + sc(24), right: bx, bottom: card.top + sc(58) };
        ui_util::fill_round_rect(g, br.left as f32, br.top as f32, sc(108) as f32, sc(34) as f32, sc(10) as f32, tokens::argb(tokens::ACCENT, if down { 190 } else if hov { 228 } else { 255 }), 0, 0.0);
        ui_util::draw_text_gp(g, t!("Показать", "Restore", tw: "復原"), br, face, sc(12) as f32, true, tokens::argb(tokens::ON_ACCENT, 255), StringAlignmentCenter);
        out.push(CardBtn { rect: br, size: (1, 1), item_idx: idx });
        return;
    }
    for &(sw, sh) in item.sizes.iter().rev() {
        let bi = out.len();
        let (hov, down) = (hover == GHit::Btn(bi), pressed == GHit::Btn(bi));
        let bw = sc(96);
        let br = RECT { left: bx - bw, top: card.top + sc(18), right: bx, bottom: card.top + sc(66) };
        ui_util::fill_round_rect(g, br.left as f32, br.top as f32, bw as f32, sc(48) as f32, sc(10) as f32, tokens::argb(0xFFFFFF, if down { 54 } else if hov { 38 } else { 20 }), ui_util::rim_col(if hov || down { 84 } else { 36 }), 1.0);
        let (pw, ph) = match (sw, sh) { (1, 1) => (sc(16), sc(16)), (2, 1) => (sc(28), sc(14)), _ => (sc(24), sc(24)) };
        ui_util::fill_round_rect(g, (br.left + (bw - pw) / 2) as f32, (br.top + sc(6) + (sc(24) - ph) / 2) as f32, pw as f32, ph as f32, sc(3) as f32, tokens::argb(tokens::ACCENT, 190), 0, 0.0);
        let badge = format!("+ {}", gallery_meta::size_badge(sw, sh));
        ui_util::draw_text_gp(g, &badge, RECT { left: br.left, top: br.bottom - sc(18), right: br.right, bottom: br.bottom - sc(2) }, face, sc(10) as f32, false, tokens::argb(tokens::FG, 240), StringAlignmentCenter);
        out.push(CardBtn { rect: br, size: (sw, sh), item_idx: idx });
        bx -= bw + sc(6);
    }
}
