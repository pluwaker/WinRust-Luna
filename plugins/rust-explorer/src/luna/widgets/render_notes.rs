//! IslandApp OLED renderer for `Notes` checklist widget: dark surface, amber header, and reminder quick-add.
use winrust_common::{luna::{WidgetInstance, island_state, tokens}, t};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
use super::{
    host_notes::{EDIT_BG_RGB, NoteEditTarget},
    state::{HitAction, HitRegion, HitVisual},
    state_notes::NoteState,
    surface::{Canvas, Palette},
    surface_oled::{OLED_AMBER_RGB, OLED_MUTED_RGB, OLED_TEXT_RGB, OLED_TILE_RGB, draw_oled_card_bg},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn draw_pencil_icon(c: &Canvas, cx: f32, cy: f32, sz: f32, argb: u32) {
    let sw = (sz * 0.14).max(1.5);
    let h = sz * 0.42;
    c.draw_line(cx - h * 0.72, cy + h * 0.88, cx + h * 0.56, cy - h * 0.40, sw * 1.4, argb);
    c.draw_line(cx + h * 0.72, cy - h * 0.56, cx + h * 0.90, cy - h * 0.74, sw * 1.4, argb);
    c.draw_line(cx - h * 0.92, cy + h * 0.96, cx - h * 0.55, cy + h * 0.88, sw, argb);
}

/// Renders the OLED `Notes` checklist + reminder quick-add card; returns `(hits, quick_add_rect, item_text_rects)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_notes(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, ns: &NoteState,
    compact_switch: Option<u8>, editing: Option<NoteEditTarget>,
    hovered_action: Option<&HitAction>, vis: impl Fn(usize) -> HitVisual,
) -> (Vec<HitRegion>, RECT, Vec<(u64, RECT)>) {
    draw_oled_card_bg(c, pal, Some(OLED_AMBER_RGB), (0.14, 0.12), 44, 0.0);
    let mut hits = Vec::new();
    let mut row_rects = Vec::new();
    let pad = c.px(16);
    let hdr_h = c.px(24);
    let pending = ns.items.iter().filter(|i| !i.done).count();
    let title = if w.title.is_empty() { t!("Заметки", "Notes", tw: "筆記").to_string() } else { w.title.clone() };
    let pen_sz = c.px(26);
    let pen_r = rect(c.w - pad - pen_sz, pad - c.px(1), c.w - pad, pad + hdr_h + c.px(1));
    let count_right = pen_r.left - c.px(6);
    let title_right = if pending > 0 { count_right - c.px(26) } else { count_right };
    let title_right = if compact_switch.is_some() { title_right - c.px(52) } else { title_right };
    c.draw_text(&title, rect(pad, pad, title_right.max(pad + c.px(40)), pad + hdr_h), c.px(16), 700, OLED_AMBER_RGB, LEFT_VCENTER);

    if pending > 0 {
        c.draw_text(&pending.to_string(), rect(count_right - c.px(28), pad, count_right, pad + hdr_h), c.px(12), 600, OLED_MUTED_RGB, RIGHT_VCENTER);
    }
    if let Some(target_page) = compact_switch {
        let sw_r = rect(count_right - c.px(74), pad + c.px(2), count_right - c.px(28), pad + hdr_h - c.px(2));
        c.fill_round_rect(sw_r.left as f32, sw_r.top as f32, (sw_r.right - sw_r.left) as f32, (sw_r.bottom - sw_r.top) as f32, c.px(8) as f32, tokens::argb(OLED_TILE_RGB, 240));
        c.draw_text(t!("Фото", "Photo", tw: "相片"), sw_r, c.px(10), 500, OLED_TEXT_RGB, CENTER_VCENTER);
        hits.push(HitRegion { rect: sw_r, action: HitAction::PageSwitch(target_page) });
    }

    let pv = vis(hits.len());
    if pv.hover_t > 0.05 || pv.pressed || pv.focused {
        let a = if pv.pressed { 65 } else { 22u8.saturating_add((pv.hover_t * 28.0).round() as u8) };
        c.fill_round_rect(pen_r.left as f32, pen_r.top as f32, (pen_r.right - pen_r.left) as f32, (pen_r.bottom - pen_r.top) as f32, c.px(7) as f32, tokens::argb(0xFFFFFF, a));
    }
    let pen_col = if pv.hover_t > 0.2 || pv.focused { OLED_AMBER_RGB } else { OLED_TEXT_RGB };
    draw_pencil_icon(c, (pen_r.left + pen_r.right) as f32 * 0.5, (pen_r.top + pen_r.bottom) as f32 * 0.5, c.px(14) as f32, tokens::argb(pen_col, 240));
    hits.push(HitRegion { rect: pen_r, action: HitAction::NoteAdd });

    let div_y = pad + hdr_h + c.px(8);
    c.fill_round_rect(pad as f32, div_y as f32, (c.w - pad * 2) as f32, c.px(1).max(1) as f32, 0.0, tokens::argb(0xFFFFFF, 22));

    let err_h = if ns.save_error.is_some() { c.px(24) } else { 0 };
    if ns.save_error.is_some() {
        c.draw_text(t!("Ошибка сохранения", "Save failed", tw: "儲存失敗"), rect(pad, c.h - pad - err_h + c.px(2), c.w - pad - c.px(66), c.h - pad), c.px(10), 500, pal.danger, LEFT_VCENTER);
        let rr = rect(c.w - pad - c.px(62), c.h - pad - err_h + c.px(2), c.w - pad, c.h - pad);
        c.fill_round_rect(rr.left as f32, rr.top as f32, (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32, c.px(6) as f32, tokens::argb(pal.danger, 56));
        c.draw_text(t!("Повтор", "Retry", tw: "重試"), rr, c.px(10), 600, OLED_TEXT_RGB, CENTER_VCENTER);
        hits.push(HitRegion { rect: rr, action: HitAction::NoteRetry });
    }

    let mut y = div_y + c.px(10);
    let row_h = c.px(28);
    let icon_w = c.px(22);
    let bottom_limit = c.h - pad - err_h;
    let input_focused = editing == Some(NoteEditTarget::QuickAdd);
    let rem_chip_h = c.px(28);
    let list_max_y = (bottom_limit - rem_chip_h - c.px(4)).max(y + row_h);

    if ns.items.is_empty() && !input_focused {
        let empty_r = rect(pad, y, c.w - pad, y + c.px(32));
        c.draw_text(t!("Задачи появятся здесь", "Tasks appear here", tw: "待辦事項將顯示於此"), empty_r, c.px(13), 400, OLED_MUTED_RGB, LEFT_VCENTER);
    }

    for item in &ns.items {
        if y + row_h > list_max_y { break; }
        let row_full = rect(pad, y, c.w - pad, y + row_h);
        let box_sz = c.px(16).max(12);
        let (bx, by) = (pad, y + (row_h - box_sz) / 2);
        let edit_r = rect(c.w - pad - icon_w * 2 - c.px(2), y + c.px(3), c.w - pad - icon_w - c.px(2), y + row_h - c.px(3));
        let del_r = rect(c.w - pad - icon_w, y + c.px(3), c.w - pad, y + row_h - c.px(3));
        let tr = rect(pad + box_sz + c.px(10), y, edit_r.left - c.px(4), y + row_h);
        let row_editing = editing == Some(NoteEditTarget::Item(item.id));
        let row_hov = matches!(hovered_action, Some(HitAction::NoteToggle(id) | HitAction::NoteEdit(id) | HitAction::NoteDelete(id)) if *id == item.id);

        if row_editing {
            c.fill_round_rect(tr.left as f32, tr.top as f32, (del_r.right - tr.left) as f32, (tr.bottom - tr.top) as f32, c.px(8) as f32, tokens::argb(EDIT_BG_RGB, 255));
            c.stroke_round_rect(tr.left as f32, tr.top as f32, (del_r.right - tr.left) as f32, (tr.bottom - tr.top) as f32, c.px(8) as f32, c.px(2).max(2) as f32, tokens::argb(OLED_AMBER_RGB, 255));
        } else if row_hov {
            c.fill_round_rect(row_full.left as f32 - 4.0, y as f32, (row_full.right - row_full.left) as f32 + 8.0, row_h as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, 16));
        }

        if item.done {
            c.fill_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(5) as f32, tokens::argb(OLED_AMBER_RGB, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.24, by as f32 + box_sz as f32 * 0.52, bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, 2.0, tokens::argb(0x0B0C0E, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, bx as f32 + box_sz as f32 * 0.78, by as f32 + box_sz as f32 * 0.28, 2.0, tokens::argb(0x0B0C0E, 255));
        } else {
            c.stroke_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(5) as f32, 1.5, tokens::argb(OLED_MUTED_RGB, 200));
        }
        if !row_editing {
            c.draw_text(&item.text, tr, c.px(13), 400, if item.done { OLED_MUTED_RGB } else { OLED_TEXT_RGB }, LEFT_VCENTER);
        }
        hits.push(HitRegion { rect: rect(pad, y, edit_r.left, y + row_h), action: HitAction::NoteToggle(item.id) });
        row_rects.push((item.id, rect(tr.left, y, del_r.right, y + row_h)));

        let ev = vis(hits.len());
        if row_hov || ev.hover_t > 0.05 {
            if ev.hover_t > 0.05 { c.fill_round_rect(edit_r.left as f32, edit_r.top as f32, (edit_r.right - edit_r.left) as f32, (edit_r.bottom - edit_r.top) as f32, c.px(5) as f32, tokens::argb(0xFFFFFF, (ev.hover_t * 32.0).round() as u8)); }
            c.draw_text("\u{270E}", edit_r, c.px(11), 400, if row_hov || ev.hover_t > 0.1 { OLED_TEXT_RGB } else { OLED_MUTED_RGB }, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: edit_r, action: HitAction::NoteEdit(item.id) });

        let dv = vis(hits.len());
        if row_hov || dv.hover_t > 0.05 {
            if dv.hover_t > 0.05 { c.fill_round_rect(del_r.left as f32, del_r.top as f32, (del_r.right - del_r.left) as f32, (del_r.bottom - del_r.top) as f32, c.px(5) as f32, tokens::argb(pal.danger, (dv.hover_t * 90.0).round() as u8)); }
            c.draw_text("\u{00D7}", del_r, c.px(14), 500, if dv.hover_t > 0.2 { OLED_TEXT_RGB } else { OLED_MUTED_RGB }, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: del_r, action: HitAction::NoteDelete(item.id) });
        y += row_h + c.px(4);
    }

    // Bottom dark quick-add / reminder input pill.
    let input_top = (bottom_limit - rem_chip_h).max(div_y + c.px(10));
    let input_r = rect(pad, input_top, c.w - pad, input_top + rem_chip_h);
    let bg = if input_focused { EDIT_BG_RGB } else { OLED_TILE_RGB };
    c.fill_round_rect(input_r.left as f32, input_r.top as f32, (input_r.right - input_r.left) as f32, rem_chip_h as f32, c.px(10) as f32, tokens::argb(bg, 255));
    c.stroke_round_rect(input_r.left as f32, input_r.top as f32, (input_r.right - input_r.left) as f32, rem_chip_h as f32, c.px(10) as f32, if input_focused { 1.8 } else { 1.0 }, if input_focused { tokens::argb(OLED_AMBER_RGB, 255) } else { tokens::argb(0xFFFFFF, 26) });
    if !input_focused {
        let active_rem = island_state::load_reminders().into_iter().filter(|r| !r.done).count();
        let ph = if active_rem > 0 {
            t!("+ Задача или «через 10 мин…»", "+ Task or \"in 10 min…\"", tw: "+ 待辦或「in 10 min…」")
        } else {
            t!("+ Задача / «через 20 мин чай»", "+ Task / \"in 20 min tea\"", tw: "+ 待辦 / 「in 20 min tea」")
        };
        c.draw_text(ph, rect(input_r.left + c.px(10), input_r.top, input_r.right - c.px(8), input_r.bottom), c.px(10), 500, OLED_MUTED_RGB, LEFT_VCENTER);
        hits.push(HitRegion { rect: input_r, action: HitAction::NoteFocusInput });
    }
    (hits, input_r, row_rects)
}
