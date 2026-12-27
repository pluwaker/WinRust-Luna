//! Renderer for the `Notes` checklist widget card with active focus ring, `+`, `✎`, and `×` controls.
use winrust_common::{luna::{WidgetInstance, tokens}, t};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
use super::{
    host_notes::{EDIT_BG_RGB, NoteEditTarget},
    state::{HitAction, HitRegion, HitVisual},
    state_notes::NoteState,
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

/// Renders the `Notes` checklist card; returns `(hits, quick_add_rect, item_text_rects)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_notes(
    c: &Canvas,
    pal: &Palette,
    w: &WidgetInstance,
    ns: &NoteState,
    compact_switch: Option<u8>,
    editing: Option<NoteEditTarget>,
    hovered_action: Option<&HitAction>,
    vis: impl Fn(usize) -> HitVisual,
) -> (Vec<HitRegion>, RECT, Vec<(u64, RECT)>) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let mut row_rects = Vec::new();
    let pad = c.px(14);
    let hdr_h = c.px(24);
    let pending = ns.items.iter().filter(|i| !i.done).count();
    let title = if w.title.is_empty() { t!("Заметки", "Notes", tw: "筆記").to_string() } else { w.title.clone() };
    c.draw_text(&title, rect(pad, pad, c.w - pad - c.px(44), pad + hdr_h), c.px(14), 600, pal.fg, LEFT_VCENTER);
    c.draw_text(&pending.to_string(), rect(c.w - pad - c.px(40), pad, c.w - pad, pad + hdr_h), c.px(12), 600, pal.accent, RIGHT_VCENTER);

    if let Some(target_page) = compact_switch {
        let sw_r = rect(c.w - pad - c.px(76), pad + c.px(2), c.w - pad - c.px(28), pad + hdr_h - c.px(2));
        c.fill_round_rect(sw_r.left as f32, sw_r.top as f32, (sw_r.right - sw_r.left) as f32, (sw_r.bottom - sw_r.top) as f32, c.px(8) as f32, pal.tile_argb);
        c.draw_text(t!("Фото", "Photo", tw: "相片"), sw_r, c.px(10), 500, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: sw_r, action: HitAction::PageSwitch(target_page) });
    }

    let input_h = c.px(28);
    let err_h = if ns.save_error.is_some() { c.px(22) } else { 0 };
    let add_w = c.px(28);
    let input_r = rect(pad, c.h - pad - input_h - err_h, c.w - pad - add_w - c.px(6), c.h - pad - err_h);
    let add_r = rect(input_r.right + c.px(6), input_r.top, c.w - pad, input_r.bottom);
    let input_focused = editing == Some(NoteEditTarget::QuickAdd);
    let iv = vis(hits.len());
    let fill = if input_focused { tokens::argb(EDIT_BG_RGB, 255) }
        else { tokens::argb(0xFFFFFF, 22u8.saturating_add((iv.hover_t * 20.0).round() as u8)) };
    c.fill_round_rect(input_r.left as f32, input_r.top as f32, (input_r.right - input_r.left) as f32, (input_r.bottom - input_r.top) as f32, c.px(8) as f32, fill);
    if input_focused || iv.focused {
        c.stroke_round_rect(input_r.left as f32, input_r.top as f32, (input_r.right - input_r.left) as f32, (input_r.bottom - input_r.top) as f32, c.px(8) as f32, c.px(2).max(2) as f32, tokens::argb(pal.accent, if input_focused { 255 } else { 150 }));
    }
    if !input_focused {
        c.draw_text(t!("Добавить задачу…", "Add a task…", tw: "新增待辦…"), rect(input_r.left + c.px(10), input_r.top, input_r.right - c.px(6), input_r.bottom), c.px(12), 400, pal.muted, LEFT_VCENTER);
    }
    hits.push(HitRegion { rect: input_r, action: HitAction::NoteFocusInput });

    let av = vis(hits.len());
    let add_fill = if av.pressed { tokens::argb(pal.accent, 200) } else { tokens::argb(pal.accent, 220u8.saturating_add((av.hover_t * 35.0).round() as u8)) };
    c.fill_round_rect(add_r.left as f32, add_r.top as f32, (add_r.right - add_r.left) as f32, (add_r.bottom - add_r.top) as f32, c.px(8) as f32, add_fill);
    c.draw_text("+", add_r, c.px(16), 600, pal.on_accent, CENTER_VCENTER);
    hits.push(HitRegion { rect: add_r, action: HitAction::NoteAdd });

    if ns.save_error.is_some() {
        c.draw_text(t!("Ошибка сохранения", "Save failed", tw: "儲存失敗"), rect(pad, c.h - pad - err_h + c.px(2), c.w - pad - c.px(66), c.h - pad), c.px(10), 500, pal.danger, LEFT_VCENTER);
        let rr = rect(c.w - pad - c.px(62), c.h - pad - err_h + c.px(2), c.w - pad, c.h - pad);
        c.fill_round_rect(rr.left as f32, rr.top as f32, (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32, c.px(6) as f32, tokens::argb(pal.danger, 56));
        c.draw_text(t!("Повтор", "Retry", tw: "重試"), rr, c.px(10), 600, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: rr, action: HitAction::NoteRetry });
    }

    let mut y = pad + hdr_h + c.px(6);
    let row_h = c.px(26);
    let icon_w = c.px(22);
    let max_y = input_r.top - c.px(6);
    if ns.items.is_empty() && y + row_h <= max_y {
        c.draw_text(t!("Добавьте задачу ниже", "Add a task below", tw: "在下方新增待辦"), rect(pad, y, c.w - pad, y + row_h), c.px(12), 400, pal.muted, LEFT_VCENTER);
    }
    for item in &ns.items {
        if y + row_h > max_y { break; }
        let row_full = rect(pad, y, c.w - pad, y + row_h);
        let box_sz = c.px(15).max(12);
        let (bx, by) = (pad, y + (row_h - box_sz) / 2);
        let edit_r = rect(c.w - pad - icon_w * 2 - c.px(2), y + c.px(2), c.w - pad - icon_w - c.px(2), y + row_h - c.px(2));
        let del_r = rect(c.w - pad - icon_w, y + c.px(2), c.w - pad, y + row_h - c.px(2));
        let tr = rect(pad + box_sz + c.px(8), y, edit_r.left - c.px(4), y + row_h);
        let row_editing = editing == Some(NoteEditTarget::Item(item.id));
        let row_hov = matches!(hovered_action, Some(HitAction::NoteToggle(id) | HitAction::NoteEdit(id) | HitAction::NoteDelete(id)) if *id == item.id);

        if row_editing {
            c.fill_round_rect(tr.left as f32, tr.top as f32, (del_r.right - tr.left) as f32, (tr.bottom - tr.top) as f32, c.px(8) as f32, tokens::argb(EDIT_BG_RGB, 255));
            c.stroke_round_rect(tr.left as f32, tr.top as f32, (del_r.right - tr.left) as f32, (tr.bottom - tr.top) as f32, c.px(8) as f32, c.px(2).max(2) as f32, tokens::argb(pal.accent, 255));
        } else if row_hov {
            c.fill_round_rect(row_full.left as f32 - 4.0, y as f32, (row_full.right - row_full.left) as f32 + 8.0, row_h as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, 16));
        }

        if item.done {
            c.fill_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(4) as f32, tokens::argb(pal.accent, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.24, by as f32 + box_sz as f32 * 0.52, bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, 2.0, tokens::argb(pal.on_accent, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, bx as f32 + box_sz as f32 * 0.78, by as f32 + box_sz as f32 * 0.28, 2.0, tokens::argb(pal.on_accent, 255));
        } else {
            c.stroke_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(4) as f32, 1.5, tokens::argb(pal.muted, 195));
        }
        if !row_editing {
            c.draw_text(&item.text, tr, c.px(12), 400, if item.done { pal.muted } else { pal.fg }, LEFT_VCENTER);
        }
        hits.push(HitRegion { rect: rect(pad, y, edit_r.left, y + row_h), action: HitAction::NoteToggle(item.id) });
        row_rects.push((item.id, rect(tr.left, y, del_r.right, y + row_h)));

        let ev = vis(hits.len());
        if row_hov || ev.hover_t > 0.05 {
            if ev.hover_t > 0.05 {
                c.fill_round_rect(edit_r.left as f32, edit_r.top as f32, (edit_r.right - edit_r.left) as f32, (edit_r.bottom - edit_r.top) as f32, c.px(5) as f32, tokens::argb(0xFFFFFF, (ev.hover_t * 32.0).round() as u8));
            }
            c.draw_text("\u{270E}", edit_r, c.px(11), 400, if row_hov || ev.hover_t > 0.1 { pal.fg } else { pal.muted }, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: edit_r, action: HitAction::NoteEdit(item.id) });

        let dv = vis(hits.len());
        if row_hov || dv.hover_t > 0.05 {
            if dv.hover_t > 0.05 {
                c.fill_round_rect(del_r.left as f32, del_r.top as f32, (del_r.right - del_r.left) as f32, (del_r.bottom - del_r.top) as f32, c.px(5) as f32, tokens::argb(pal.danger, (dv.hover_t * 90.0).round() as u8));
            }
            c.draw_text("\u{00D7}", del_r, c.px(14), 500, if dv.hover_t > 0.2 { pal.fg } else { pal.muted }, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: del_r, action: HitAction::NoteDelete(item.id) });
        y += row_h + c.px(2);
    }
    (hits, input_r, row_rects)
}
