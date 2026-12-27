//! Renderers for `Photo`, `Notes`, `CpuMemory`, and `Timer` Luna widget cards.
use winrust_common::{luna::{WidgetInstance, tokens}, t, tf};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    super::data::{photo_cache::{self, PhotoKey, PhotoStatus}, sysmon},
    state::{HitAction, HitRegion, NoteState, format_remaining_ceil},
    surface::{Canvas, Palette},
};
use winrust_common::luna::store::TimerState;

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

pub(crate) fn render_photo(c: &Canvas, pal: &Palette, w: &WidgetInstance) {
    if !w.asset_id.is_empty() {
        let key = PhotoKey {
            asset_id: w.asset_id.clone(),
            w: c.w.max(1) as u32,
            h: c.h.max(1) as u32,
            crop_x: w.crop_x,
            crop_y: w.crop_y,
            zoom: w.zoom,
        };
        match photo_cache::get_or_request(key) {
            PhotoStatus::Ready(pic) => {
                c.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, tokens::WIDGET_RADIUS);
                let stroke = c.px(1).max(1) as f32;
                c.stroke_round_rect(stroke * 0.5, stroke * 0.5, (c.w as f32 - stroke).max(1.0), (c.h as f32 - stroke).max(1.0), c.px(tokens::WIDGET_RADIUS) as f32, stroke, pal.rim_argb);
                return;
            }
            PhotoStatus::Loading => {
                c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
                let lbl = t!("Загрузка…", "Loading…", tw: "載入中…");
                c.draw_text(lbl, rect(c.px(12), 0, c.w - c.px(12), c.h), c.px(12), 400, pal.muted, CENTER_VCENTER);
                return;
            }
            PhotoStatus::Failed => {
                c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
                let lbl = t!("Нет файла", "Missing file", tw: "找不到檔案");
                c.draw_text(lbl, rect(c.px(12), 0, c.w - c.px(12), c.h), c.px(12), 500, pal.danger, CENTER_VCENTER);
                return;
            }
        }
    }
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let lbl = t!("Фото", "Photo", tw: "相片");
    c.draw_text(lbl, rect(c.px(12), 0, c.w - c.px(12), c.h), c.px(14), 500, pal.muted, CENTER_VCENTER);
}

/// Renders the `Notes` checklist card and returns clickable hit targets plus the input box rect (in client px).
pub(crate) fn render_notes(c: &Canvas, pal: &Palette, w: &WidgetInstance, ns: &NoteState, compact_switch: Option<u8>) -> (Vec<HitRegion>, RECT) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(14);
    let hdr_h = c.px(24);
    let pending = ns.items.iter().filter(|i| !i.done).count();
    let title = if w.title.is_empty() { t!("Заметки", "Notes", tw: "筆記").to_string() } else { w.title.clone() };
    let title_r = rect(pad, pad, c.w - pad - c.px(44), pad + hdr_h);
    c.draw_text(&title, title_r, c.px(14), 600, pal.fg, LEFT_VCENTER);
    let count_str = pending.to_string();
    c.draw_text(&count_str, rect(c.w - pad - c.px(40), pad, c.w - pad, pad + hdr_h), c.px(12), 600, pal.accent, RIGHT_VCENTER);

    if let Some(target_page) = compact_switch {
        let sw_r = rect(c.w - pad - c.px(76), pad + c.px(2), c.w - pad - c.px(28), pad + hdr_h - c.px(2));
        c.fill_round_rect(sw_r.left as f32, sw_r.top as f32, (sw_r.right - sw_r.left) as f32, (sw_r.bottom - sw_r.top) as f32, c.px(8) as f32, pal.tile_argb);
        c.draw_text(t!("Фото", "Photo", tw: "相片"), sw_r, c.px(10), 500, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: sw_r, action: HitAction::PageSwitch(target_page) });
    }

    let input_h = c.px(26);
    let err_h = if ns.save_error.is_some() { c.px(22) } else { 0 };
    let input_r = rect(pad, c.h - pad - input_h - err_h, c.w - pad, c.h - pad - err_h);
    c.fill_round_rect(input_r.left as f32, input_r.top as f32, (input_r.right - input_r.left) as f32, (input_r.bottom - input_r.top) as f32, c.px(8) as f32, pal.tile_argb);
    hits.push(HitRegion { rect: input_r, action: HitAction::NoteFocusInput });

    if ns.save_error.is_some() {
        let er = rect(pad, c.h - pad - err_h + c.px(2), c.w - pad - c.px(66), c.h - pad);
        c.draw_text(t!("Ошибка сохранения", "Save failed", tw: "儲存失敗"), er, c.px(10), 500, pal.danger, LEFT_VCENTER);
        let rr = rect(c.w - pad - c.px(62), c.h - pad - err_h + c.px(2), c.w - pad, c.h - pad);
        c.fill_round_rect(rr.left as f32, rr.top as f32, (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32, c.px(6) as f32, tokens::argb(pal.danger, 48));
        c.draw_text(t!("Повтор", "Retry", tw: "重試"), rr, c.px(10), 600, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: rr, action: HitAction::NoteRetry });
    }

    let mut y = pad + hdr_h + c.px(6);
    let row_h = c.px(24);
    let max_y = input_r.top - c.px(6);
    if ns.items.is_empty() && y + row_h <= max_y {
        c.draw_text(t!("Добавьте задачу ниже", "Add a task below", tw: "在下方新增待辦"), rect(pad, y, c.w - pad, y + row_h), c.px(12), 400, pal.muted, LEFT_VCENTER);
    }
    for item in &ns.items {
        if y + row_h > max_y { break; }
        let box_sz = c.px(15).max(12);
        let bx = pad;
        let by = y + (row_h - box_sz) / 2;
        if item.done {
            c.fill_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(4) as f32, tokens::argb(pal.accent, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.24, by as f32 + box_sz as f32 * 0.52, bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, 2.0, tokens::argb(pal.on_accent, 255));
            c.draw_line(bx as f32 + box_sz as f32 * 0.44, by as f32 + box_sz as f32 * 0.72, bx as f32 + box_sz as f32 * 0.78, by as f32 + box_sz as f32 * 0.28, 2.0, tokens::argb(pal.on_accent, 255));
        } else {
            c.stroke_round_rect(bx as f32, by as f32, box_sz as f32, box_sz as f32, c.px(4) as f32, 1.5, tokens::argb(pal.muted, 180));
        }
        let color = if item.done { pal.muted } else { pal.fg };
        let tr = rect(pad + box_sz + c.px(8), y, c.w - pad, y + row_h);
        c.draw_text(&item.text, tr, c.px(12), 400, color, LEFT_VCENTER);
        hits.push(HitRegion { rect: rect(pad, y, c.w - pad, y + row_h), action: HitAction::NoteToggle(item.id) });
        y += row_h + c.px(2);
    }
    (hits, input_r)
}

fn draw_sparkline(c: &Canvas, x: i32, y: i32, w: i32, h: i32, data: &[Option<u8>], argb: u32) {
    if w < 10 || h < 8 || data.is_empty() { return; }
    let n = data.len().max(2);
    let step = w as f32 / (n - 1) as f32;
    let mut seg = Vec::with_capacity(n);
    for (i, sample) in data.iter().enumerate() {
        if let Some(pct) = sample {
            let px = x as f32 + i as f32 * step;
            let py = y as f32 + h as f32 * (1.0 - (*pct as f32 / 100.0).clamp(0.0, 1.0));
            seg.push(PointF { X: px, Y: py });
        } else {
            if seg.len() >= 2 { c.draw_polyline(&seg, c.px(2).max(1) as f32, argb); }
            seg.clear();
        }
    }
    if seg.len() >= 2 { c.draw_polyline(&seg, c.px(2).max(1) as f32, argb); }
}

pub(crate) fn render_cpu_memory(c: &Canvas, pal: &Palette) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let snap = sysmon::snapshot();
    let pad = c.px(14);
    let half = (c.h - pad * 2 - c.px(6)) / 2;
    let lbl_cpu = t!("ЦП", "CPU", tw: "CPU");
    let lbl_mem = t!("Память", "Memory", tw: "記憶體");
    let cpu_str = sysmon::format_pct(snap.cpu_pct);
    let mem_str = sysmon::format_pct(snap.mem_pct);

    c.draw_text(lbl_cpu, rect(pad, pad, c.w - pad - c.px(42), pad + c.px(18)), c.px(11), 500, pal.muted, LEFT_VCENTER);
    c.draw_text(&cpu_str, rect(c.w - pad - c.px(46), pad, c.w - pad, pad + c.px(18)), c.px(13), 600, pal.fg, RIGHT_VCENTER);
    draw_sparkline(c, pad, pad + c.px(20), c.w - pad * 2, (half - c.px(22)).max(10), &snap.cpu_history, tokens::argb(pal.accent, 235));

    let y2 = pad + half + c.px(6);
    c.draw_text(lbl_mem, rect(pad, y2, c.w - pad - c.px(42), y2 + c.px(18)), c.px(11), 500, pal.muted, LEFT_VCENTER);
    c.draw_text(&mem_str, rect(c.w - pad - c.px(46), y2, c.w - pad, y2 + c.px(18)), c.px(13), 600, pal.fg, RIGHT_VCENTER);
    draw_sparkline(c, pad, y2 + c.px(20), c.w - pad * 2, (half - c.px(22)).max(10), &snap.mem_history, tokens::argb(pal.success, 225));
}

pub(crate) fn render_timer(c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let now = super::super::data::weather::now_utc_ms();
    let rem = t.effective_remaining_ms(now);
    let total = (t.duration_secs as u64 * 1000).max(1);
    let frac = (rem as f32 / total as f32).clamp(0.0, 1.0);
    let finished = !t.running && rem == 0;
    let pad = c.px(12);
    let wide = w.w >= 2;
    let cx = if wide { pad + c.px(52) } else { c.w / 2 } as f32;
    let cy = (c.h / 2 - if wide { 0 } else { c.px(12) }) as f32;
    let r = (c.h.min(if wide { c.h } else { c.w }) as f32 * if wide { 0.34 } else { 0.30 }).max(18.0);
    let stroke = c.px(5).max(3) as f32;

    c.stroke_arc(cx, cy, r, stroke, 0.0, 360.0, tokens::argb(0xFFFFFF, 34));
    if frac > 0.0 {
        c.stroke_arc(cx, cy, r, stroke, -90.0, 360.0 * frac, tokens::argb(if finished { pal.danger } else { pal.accent }, 255));
    }
    let time_str = format_remaining_ceil(rem);
    let time_r = rect((cx - r * 0.9) as i32, (cy - c.px(12) as f32) as i32, (cx + r * 0.9) as i32, (cy + c.px(12) as f32) as i32);
    c.draw_text(&time_str, time_r, c.px(if time_str.len() > 5 { 13 } else { 18 }), 600, pal.fg, CENTER_VCENTER);

    let (btn_l, btn_t, btn_r, btn_b) = if wide {
        (c.w / 2 - c.px(10), pad + c.px(14), c.w - pad, pad + c.px(44))
    } else {
        (pad, c.h - pad - c.px(26), c.w - pad - c.px(32), c.h - pad)
    };
    let main_r = rect(btn_l, btn_t, btn_r, btn_b);
    c.fill_round_rect(main_r.left as f32, main_r.top as f32, (main_r.right - main_r.left) as f32, (main_r.bottom - main_r.top) as f32, c.px(10) as f32, tokens::argb(pal.accent, 235));
    let (lbl, act) = if finished {
        (t!("Повторить", "Repeat", tw: "重複"), HitAction::TimerRepeat)
    } else if t.running {
        (t!("Пауза", "Pause", tw: "暫停"), HitAction::TimerToggle)
    } else {
        (t!("Старт", "Start", tw: "開始"), HitAction::TimerToggle)
    };
    c.draw_text(lbl, main_r, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
    hits.push(HitRegion { rect: main_r, action: act });

    let rst_r = if wide {
        rect(c.w / 2 - c.px(10), btn_b + c.px(6), c.w - pad, btn_b + c.px(30))
    } else {
        rect(btn_r + c.px(4), btn_t, c.w - pad, btn_b)
    };
    c.fill_round_rect(rst_r.left as f32, rst_r.top as f32, (rst_r.right - rst_r.left) as f32, (rst_r.bottom - rst_r.top) as f32, c.px(8) as f32, pal.tile_argb);
    let rst_lbl = if wide { t!("Сброс", "Reset", tw: "重設") } else { "\u{21BA}" };
    c.draw_text(rst_lbl, rst_r, c.px(11), 500, pal.fg, CENTER_VCENTER);
    hits.push(HitRegion { rect: rst_r, action: HitAction::TimerReset });

    if wide {
        let presets_min: [u32; 4] = [5, 15, 25, 50];
        let py = c.h - pad - c.px(24);
        let pw = (c.w - pad - c.w / 2 + c.px(10) - c.px(9)) / 4;
        for (i, m) in presets_min.iter().enumerate() {
            let px0 = c.w / 2 - c.px(10) + i as i32 * (pw + c.px(3));
            let pr = rect(px0, py, px0 + pw, py + c.px(22));
            let active = t.duration_secs == m * 60;
            c.fill_round_rect(pr.left as f32, pr.top as f32, (pr.right - pr.left) as f32, (pr.bottom - pr.top) as f32, c.px(6) as f32, if active { tokens::argb(pal.accent, 64) } else { pal.tile_argb });
            let pl = tf!("{}м", "{}m", tw: "{}分", m);
            c.draw_text(&pl, pr, c.px(10), 500, pal.fg, CENTER_VCENTER);
            hits.push(HitRegion { rect: pr, action: HitAction::TimerPreset(m * 60) });
        }
    }
    hits
}
