//! Renderers for `Photo`, `CpuMemory`, and `Timer` Luna widget cards.
use winrust_common::{luna::{WidgetInstance, store::TimerState, tokens}, t, tf};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    super::data::{photo_cache::{self, PhotoKey, PhotoStatus}, sysmon},
    host_counters,
    state::{HitAction, HitRegion, HitVisual, format_remaining_ceil},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const MEM_BLUE_RGB: u32 = 0x5AC8FA;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn draw_image_icon(c: &Canvas, cx: f32, cy: f32, sz: f32, color: u32) {
    let (x, y) = (cx - sz * 0.5, cy - sz * 0.42);
    let (w, h) = (sz, sz * 0.84);
    let stroke = c.px(2).max(1) as f32;
    c.stroke_round_rect(x, y, w, h, sz * 0.14, stroke, color);
    c.fill_circle(x + w * 0.30, y + h * 0.32, sz * 0.08, color);
    let pts = [
        PointF { X: x + w * 0.14, Y: y + h * 0.78 },
        PointF { X: x + w * 0.42, Y: y + h * 0.48 },
        PointF { X: x + w * 0.60, Y: y + h * 0.66 },
        PointF { X: x + w * 0.74, Y: y + h * 0.52 },
        PointF { X: x + w * 0.88, Y: y + h * 0.78 },
    ];
    c.draw_polyline(&pts, stroke, color);
}

fn draw_play_pause_glyph(c: &Canvas, cx: f32, cy: f32, s: f32, playing: bool, argb: u32) {
    if playing {
        let bw = (s * 0.30).max(2.5);
        let gap = (s * 0.24).max(2.5);
        c.fill_round_rect(cx - gap * 0.5 - bw, cy - s * 0.55, bw, s * 1.1, 1.2, argb);
        c.fill_round_rect(cx + gap * 0.5, cy - s * 0.55, bw, s * 1.1, 1.2, argb);
    } else {
        let pts = [
            PointF { X: cx - s * 0.34, Y: cy - s * 0.52 },
            PointF { X: cx + s * 0.56, Y: cy },
            PointF { X: cx - s * 0.34, Y: cy + s * 0.52 },
        ];
        c.fill_poly(&pts, argb);
    }
}

pub(crate) fn render_photo(c: &Canvas, pal: &Palette, w: &WidgetInstance, vis: impl Fn(usize) -> HitVisual) -> Vec<HitRegion> {
    let mut hits = Vec::new();
    if !w.asset_id.is_empty() {
        let key = PhotoKey {
            asset_id: w.asset_id.clone(), w: c.w.max(1) as u32, h: c.h.max(1) as u32,
            crop_x: w.crop_x, crop_y: w.crop_y, zoom: w.zoom,
        };
        let (status, enqueued) = photo_cache::get_or_request_tracked(key);
        if enqueued { host_counters::record_photo_decode(&w.id); }
        match status {
            PhotoStatus::Ready(pic) | PhotoStatus::Reloading(pic) => {
                c.draw_pbgra_rounded(&pic.bgra, pic.w as i32, pic.h as i32, tokens::WIDGET_RADIUS);
                let stroke = c.px(1).max(1) as f32;
                c.stroke_round_rect(stroke * 0.5, stroke * 0.5, (c.w as f32 - stroke).max(1.0), (c.h as f32 - stroke).max(1.0), c.px(tokens::WIDGET_RADIUS) as f32, stroke, pal.rim_argb);
                return hits;
            }
            PhotoStatus::Loading => {
                c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
                c.draw_text(t!("Загрузка…", "Loading…", tw: "載入中…"), rect(c.px(12), 0, c.w - c.px(12), c.h), c.px(12), 400, pal.muted, CENTER_VCENTER);
                return hits;
            }
            PhotoStatus::Failed => {
                c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
                c.draw_text(t!("Нет файла", "Missing file", tw: "找不到檔案"), rect(c.px(12), 0, c.w - c.px(12), c.h), c.px(12), 500, pal.danger, CENTER_VCENTER);
                hits.push(HitRegion { rect: rect(0, 0, c.w, c.h), action: HitAction::PhotoPick });
                return hits;
            }
        }
    }
    let v = vis(0);
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    if v.hover_t > 0.01 || v.pressed || v.focused {
        let a = if v.pressed { 34 } else { (v.hover_t.max(if v.focused { 0.6 } else { 0.0 }) * 22.0).round() as u8 };
        let rim = (v.hover_t.max(if v.focused { 0.8 } else { 0.0 }) * 170.0).round() as u8;
        c.fill_round_rect(1.0, 1.0, (c.w - 2).max(1) as f32, (c.h - 2).max(1) as f32, c.px(tokens::WIDGET_RADIUS) as f32, tokens::argb(pal.accent, a));
        c.stroke_round_rect(1.0, 1.0, (c.w - 2).max(1) as f32, (c.h - 2).max(1) as f32, c.px(tokens::WIDGET_RADIUS) as f32, c.px(2).max(1) as f32, tokens::argb(pal.accent, rim));
    }
    let icon_sz = c.px(42).min(c.h / 3).max(26) as f32;
    let icon_rgb = if v.hover_t > 0.25 { pal.accent } else { pal.muted };
    draw_image_icon(c, c.w as f32 * 0.5, c.h as f32 * 0.45, icon_sz, tokens::argb(icon_rgb, 215));
    let ty = (c.h as f32 * 0.45 + icon_sz * 0.55) as i32;
    c.draw_text(t!("Добавить фото", "Add photo", tw: "新增相片"), rect(c.px(12), ty, c.w - c.px(12), ty + c.px(24)), c.px(13), 500, if v.hover_t > 0.25 { pal.fg } else { pal.muted }, CENTER_VCENTER);
    hits.push(HitRegion { rect: rect(0, 0, c.w, c.h), action: HitAction::PhotoPick });
    hits
}

fn draw_sparkline(c: &Canvas, x: i32, y: i32, w: i32, h: i32, data: &[Option<u8>], argb: u32) {
    if w < 10 || h < 8 || data.is_empty() { return; }
    let n = data.len().max(2);
    let step = w as f32 / (n - 1) as f32;
    let mut seg = Vec::with_capacity(n);
    let mut last_pt: Option<PointF> = None;
    let stroke = c.px(2).max(1) as f32;
    for (i, sample) in data.iter().enumerate() {
        if let Some(pct) = sample {
            let pt = PointF { X: x as f32 + i as f32 * step, Y: y as f32 + h as f32 * (1.0 - (*pct as f32 / 100.0).clamp(0.0, 1.0)) };
            seg.push(pt);
            last_pt = Some(pt);
        } else {
            if seg.len() >= 2 { c.draw_polyline(&seg, stroke, argb); }
            seg.clear();
        }
    }
    if seg.len() >= 2 { c.draw_polyline(&seg, stroke, argb); }
    if let Some(pt) = last_pt {
        c.fill_circle(pt.X, pt.Y, c.px(3).max(2) as f32, argb);
    }
}

pub(crate) fn render_cpu_memory(c: &Canvas, pal: &Palette, w: &WidgetInstance) {
    let snap = sysmon::snapshot();
    render_cpu_memory_snap(c, pal, w, &snap);
}

pub(crate) fn render_cpu_memory_snap(c: &Canvas, pal: &Palette, w: &WidgetInstance, snap: &sysmon::SysSnapshot) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    if w.w == 1 && w.h == 1 {
        let pad = c.px(12);
        c.draw_text(t!("ЦП", "CPU", tw: "CPU"), rect(pad, pad, c.w - pad, pad + c.px(16)), c.px(12), 500, pal.muted, LEFT_VCENTER);
        let hero = snap.cpu_pct.map_or_else(|| "\u{2014}".to_string(), |v| format!("{v} %"));
        c.draw_text(&hero, rect(pad, pad + c.px(16), c.w - pad, pad + c.px(50)), c.px(28), 700, pal.fg, LEFT_VCENTER);
        let spark_y = pad + c.px(58);
        let spark_h = (c.h - pad - c.px(26) - spark_y).max(16);
        draw_sparkline(c, pad, spark_y, c.w - pad * 2, spark_h, &snap.cpu_history, tokens::argb(pal.success, 245));
        let by = c.h - pad - c.px(18);
        let mem_s = snap.mem_pct.map_or_else(|| "\u{2014}".to_string(), |v| format!("{v} %"));
        c.draw_text(t!("Память", "Memory", tw: "記憶體"), rect(pad, by, c.w - pad - c.px(44), by + c.px(18)), c.px(12), 400, pal.muted, LEFT_VCENTER);
        c.draw_text(&mem_s, rect(c.w - pad - c.px(48), by, c.w - pad, by + c.px(18)), c.px(12), 600, MEM_BLUE_RGB, RIGHT_VCENTER);
        return;
    }
    let pad = c.px(14);
    let half = (c.h - pad * 2 - c.px(6)) / 2;
    c.draw_text(t!("ЦП", "CPU", tw: "CPU"), rect(pad, pad, c.w - pad - c.px(42), pad + c.px(18)), c.px(11), 500, pal.muted, LEFT_VCENTER);
    c.draw_text(&sysmon::format_pct(snap.cpu_pct), rect(c.w - pad - c.px(46), pad, c.w - pad, pad + c.px(18)), c.px(13), 600, pal.fg, RIGHT_VCENTER);
    draw_sparkline(c, pad, pad + c.px(20), c.w - pad * 2, (half - c.px(22)).max(10), &snap.cpu_history, tokens::argb(pal.success, 235));
    let y2 = pad + half + c.px(6);
    c.draw_text(t!("Память", "Memory", tw: "記憶體"), rect(pad, y2, c.w - pad - c.px(42), y2 + c.px(18)), c.px(11), 500, pal.muted, LEFT_VCENTER);
    c.draw_text(&sysmon::format_pct(snap.mem_pct), rect(c.w - pad - c.px(46), y2, c.w - pad, y2 + c.px(18)), c.px(13), 600, MEM_BLUE_RGB, RIGHT_VCENTER);
    draw_sparkline(c, pad, y2 + c.px(20), c.w - pad * 2, (half - c.px(22)).max(10), &snap.mem_history, tokens::argb(MEM_BLUE_RGB, 225));
}

pub(crate) fn render_timer(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState,
    card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let rem = t.effective_remaining_ms(super::super::data::weather::now_utc_ms());
    let total = (t.duration_secs as u64 * 1000).max(1);
    let frac = (rem as f32 / total as f32).clamp(0.0, 1.0);
    let finished = !t.running && rem == 0;
    let time_str = format_remaining_ceil(rem);
    let main_act = if finished { HitAction::TimerRepeat } else { HitAction::TimerToggle };

    if w.w == 1 && w.h == 1 {
        let stroke = c.px(6).max(4) as f32;
        let r = (c.px(54) as f32).min(c.w.min(c.h) as f32 * 0.36).max(24.0);
        let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
        let ring_r = rect((cx - r) as i32, (cy - r) as i32, (cx + r) as i32, (cy + r) as i32);
        let mv = vis(0);
        if mv.hover_t > 0.05 || mv.pressed {
            c.fill_circle(cx, cy, r - stroke * 0.5, tokens::argb(0xFFFFFF, if mv.pressed { 28 } else { (mv.hover_t * 16.0).round() as u8 }));
        }
        c.stroke_arc(cx, cy, r, stroke, 0.0, 360.0, tokens::argb(pal.accent, 52));
        if frac > 0.0 {
            c.stroke_arc(cx, cy, r, stroke, -90.0, 360.0 * frac, tokens::argb(if finished { pal.danger } else { pal.accent }, 245));
        }
        draw_play_pause_glyph(c, cx, cy - c.px(13) as f32, c.px(15) as f32, t.running, tokens::argb(pal.fg, 250));
        let ts_px = c.px(if time_str.len() > 5 { 14 } else { 19 });
        c.draw_text(&time_str, rect((cx - r * 0.85) as i32, cy as i32 - c.px(1), (cx + r * 0.85) as i32, cy as i32 + c.px(24)), ts_px, 600, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: ring_r, action: main_act });

        let rst_sz = c.px(24);
        let pad = c.px(10);
        let rst_r = rect(c.w - pad - rst_sz, pad, c.w - pad, pad + rst_sz);
        let rv = vis(hits.len());
        if card_hovered || rv.hover_t > 0.05 || rv.focused || rv.pressed {
            let a = if rv.pressed { 85 } else { 26u8.saturating_add((rv.hover_t * 36.0).round() as u8) };
            c.fill_round_rect(rst_r.left as f32, rst_r.top as f32, rst_sz as f32, rst_sz as f32, c.px(7) as f32, tokens::argb(0xFFFFFF, a));
            c.draw_text("\u{21BA}", rst_r, c.px(13), 500, pal.fg, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: rst_r, action: HitAction::TimerReset });
        return hits;
    }

    let pad = c.px(12);
    let r = (c.h as f32 * 0.34).max(18.0);
    let stroke = c.px(5).max(3) as f32;
    let (cx, cy) = (pad as f32 + r + c.px(8) as f32, c.h as f32 * 0.5);
    c.stroke_arc(cx, cy, r, stroke, 0.0, 360.0, tokens::argb(0xFFFFFF, 34));
    if frac > 0.0 { c.stroke_arc(cx, cy, r, stroke, -90.0, 360.0 * frac, tokens::argb(if finished { pal.danger } else { pal.accent }, 255)); }
    c.draw_text(&time_str, rect((cx - r * 0.9) as i32, (cy - c.px(12) as f32) as i32, (cx + r * 0.9) as i32, (cy + c.px(12) as f32) as i32), c.px(if time_str.len() > 5 { 13 } else { 18 }), 600, pal.fg, CENTER_VCENTER);

    let (btn_l, btn_t, btn_r, btn_b) = (c.w / 2 + c.px(4), pad + c.px(14), c.w - pad, pad + c.px(44));
    let main_r = rect(btn_l, btn_t, btn_r, btn_b);
    let mv = vis(hits.len());
    c.fill_round_rect(main_r.left as f32, main_r.top as f32, (main_r.right - main_r.left) as f32, (main_r.bottom - main_r.top) as f32, c.px(10) as f32, tokens::argb(pal.accent, if mv.pressed { 195 } else { 228u8.saturating_add((mv.hover_t * 27.0).round() as u8) }));
    let lbl = if finished { t!("Повторить", "Repeat", tw: "重複") } else if t.running { t!("Пауза", "Pause", tw: "暫停") } else { t!("Старт", "Start", tw: "開始") };
    c.draw_text(lbl, main_r, c.px(11), 600, pal.on_accent, CENTER_VCENTER);
    hits.push(HitRegion { rect: main_r, action: main_act });

    let rst_r = rect(btn_l, btn_b + c.px(6), c.w - pad, btn_b + c.px(30));
    let rv = vis(hits.len());
    c.fill_round_rect(rst_r.left as f32, rst_r.top as f32, (rst_r.right - rst_r.left) as f32, (rst_r.bottom - rst_r.top) as f32, c.px(8) as f32, tokens::argb(0xFFFFFF, 22u8.saturating_add((rv.hover_t * 32.0).round() as u8)));
    c.draw_text(t!("Сброс", "Reset", tw: "重設"), rst_r, c.px(11), 500, pal.fg, CENTER_VCENTER);
    hits.push(HitRegion { rect: rst_r, action: HitAction::TimerReset });

    let presets_min: [u32; 4] = [5, 15, 25, 50];
    let py = c.h - pad - c.px(24);
    let pw = (c.w - pad - btn_l - c.px(9)) / 4;
    for (i, m) in presets_min.iter().enumerate() {
        let px0 = btn_l + i as i32 * (pw + c.px(3));
        let pr = rect(px0, py, px0 + pw, py + c.px(22));
        let pv = vis(hits.len());
        let bg = if t.duration_secs == m * 60 { tokens::argb(pal.accent, 72u8.saturating_add((pv.hover_t * 36.0).round() as u8)) }
            else { tokens::argb(0xFFFFFF, 20u8.saturating_add((pv.hover_t * 28.0).round() as u8)) };
        c.fill_round_rect(pr.left as f32, pr.top as f32, (pr.right - pr.left) as f32, (pr.bottom - pr.top) as f32, c.px(6) as f32, bg);
        c.draw_text(&tf!("{}м", "{}m", tw: "{}分", m), pr, c.px(10), 500, pal.fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: pr, action: HitAction::TimerPreset(m * 60) });
    }
    hits
}
