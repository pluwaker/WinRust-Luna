//! IslandApp OLED renderers for `CpuMemory` (glowing cyan/blue bars) and `Timer` (amber ring + pill + 5 chips).
use winrust_common::{luna::{WidgetInstance, store::TimerState, tokens}, t, tf};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    super::data::sysmon,
    state::{HitAction, HitRegion, HitVisual, format_remaining_ceil},
    surface::{Canvas, Palette},
    surface_oled::{
        OLED_AMBER_RGB, OLED_BLUE_RGB, OLED_CYAN_RGB, OLED_MUTED_RGB, OLED_TEXT_RGB,
        draw_h_grad_round_rect, draw_oled_card_bg,
    },
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const RIGHT_VCENTER: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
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

fn draw_glow_bar(c: &Canvas, x: i32, y: i32, w: i32, h: i32, pct: Option<u8>, c1: u32, c2: u32) {
    let bw = w.max(12) as f32;
    let bh = h.max(5) as f32;
    let r = bh * 0.5;
    c.fill_round_rect(x as f32, y as f32, bw, bh, r, tokens::argb(0xFFFFFF, 22));
    if let Some(p) = pct {
        let frac = (p as f32 / 100.0).clamp(0.0, 1.0);
        let fw = (bw * frac).max(if frac > 0.0 { bh } else { 0.0 });
        if fw > 0.0 {
            c.fill_round_rect(x as f32 - 1.0, y as f32 - 1.5, fw + 2.0, bh + 3.0, r + 1.5, tokens::argb(c1, 48));
            draw_h_grad_round_rect(c, x as f32, y as f32, fw, bh, r, tokens::argb(c1, 255), tokens::argb(c2, 255));
        }
    }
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
        c.fill_circle(pt.X, pt.Y, c.px(4).max(3) as f32, tokens::argb(argb & 0x00FF_FFFF, 72));
        c.fill_circle(pt.X, pt.Y, c.px(2).max(2) as f32, argb);
    }
}

pub(crate) fn render_cpu_memory_snap(c: &Canvas, pal: &Palette, w: &WidgetInstance, snap: &sysmon::SysSnapshot) {
    draw_oled_card_bg(c, pal, Some(OLED_CYAN_RGB), (0.18, 0.14), 48, 0.0);
    if w.w == 1 && w.h == 1 {
        let pad = c.px(12);
        c.draw_text(t!("ЦП", "CPU", tw: "CPU"), rect(pad, pad, c.w - pad, pad + c.px(15)), c.px(11), 600, OLED_MUTED_RGB, LEFT_VCENTER);
        let hero = snap.cpu_pct.map_or_else(|| "\u{2014}".to_string(), |v| format!("{v}%"));
        c.draw_text(&hero, rect(pad, pad + c.px(14), c.w - pad, pad + c.px(46)), c.px(28), 700, OLED_TEXT_RGB, LEFT_VCENTER);
        draw_glow_bar(c, pad, pad + c.px(49), c.w - pad * 2, c.px(6), snap.cpu_pct, OLED_CYAN_RGB, OLED_BLUE_RGB);
        let spark_y = pad + c.px(62);
        let spark_h = (c.h - pad - c.px(32) - spark_y).max(14);
        draw_sparkline(c, pad, spark_y, c.w - pad * 2, spark_h, &snap.cpu_history, tokens::argb(OLED_CYAN_RGB, 240));
        let by = c.h - pad - c.px(24);
        let mem_s = snap.mem_pct.map_or_else(|| "\u{2014}".to_string(), |v| format!("{v}%"));
        c.draw_text(t!("Память", "Memory", tw: "記憶體"), rect(pad, by, c.w - pad - c.px(40), by + c.px(15)), c.px(10), 500, OLED_MUTED_RGB, LEFT_VCENTER);
        c.draw_text(&mem_s, rect(c.w - pad - c.px(44), by, c.w - pad, by + c.px(15)), c.px(11), 600, OLED_BLUE_RGB, RIGHT_VCENTER);
        draw_glow_bar(c, pad, by + c.px(17), c.w - pad * 2, c.px(5), snap.mem_pct, OLED_BLUE_RGB, 0x0A84FF);
        return;
    }
    let pad = c.px(14);
    let half = (c.h - pad * 2 - c.px(10)) / 2;
    c.draw_text(t!("ЦП", "CPU", tw: "CPU"), rect(pad, pad, c.w - pad - c.px(44), pad + c.px(18)), c.px(11), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    c.draw_text(&sysmon::format_pct(snap.cpu_pct), rect(c.w - pad - c.px(48), pad, c.w - pad, pad + c.px(18)), c.px(14), 700, OLED_CYAN_RGB, RIGHT_VCENTER);
    draw_glow_bar(c, pad, pad + c.px(20), c.w - pad * 2, c.px(6), snap.cpu_pct, OLED_CYAN_RGB, OLED_BLUE_RGB);
    draw_sparkline(c, pad, pad + c.px(30), c.w - pad * 2, (half - c.px(32)).max(10), &snap.cpu_history, tokens::argb(OLED_CYAN_RGB, 235));

    let y2 = pad + half + c.px(10);
    c.draw_text(t!("Память", "Memory", tw: "記憶體"), rect(pad, y2, c.w - pad - c.px(44), y2 + c.px(18)), c.px(11), 600, OLED_MUTED_RGB, LEFT_VCENTER);
    c.draw_text(&sysmon::format_pct(snap.mem_pct), rect(c.w - pad - c.px(48), y2, c.w - pad, y2 + c.px(18)), c.px(14), 700, OLED_BLUE_RGB, RIGHT_VCENTER);
    draw_glow_bar(c, pad, y2 + c.px(20), c.w - pad * 2, c.px(6), snap.mem_pct, OLED_BLUE_RGB, 0x0A84FF);
    draw_sparkline(c, pad, y2 + c.px(30), c.w - pad * 2, (half - c.px(32)).max(10), &snap.mem_history, tokens::argb(OLED_BLUE_RGB, 230));
}

pub(crate) fn render_timer(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState,
    card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    let rem = t.effective_remaining_ms(super::super::data::weather::now_utc_ms());
    let total = (t.duration_secs as u64 * 1000).max(1);
    let frac = (rem as f32 / total as f32).clamp(0.0, 1.0);
    render_timer_with_frac(c, pal, w, t, frac, card_hovered, vis)
}

pub(crate) fn render_timer_with_frac(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState,
    ring_frac: f32, card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    let rem = t.effective_remaining_ms(super::super::data::weather::now_utc_ms());
    let finished = !t.running && rem == 0;
    let ring_rgb = if finished { pal.danger } else { OLED_AMBER_RGB };
    draw_oled_card_bg(c, pal, Some(ring_rgb), (0.28, 0.50), if t.running { 68 } else { 44 }, if card_hovered { 0.7 } else { 0.0 });
    let mut hits = Vec::new();
    let frac = ring_frac.clamp(0.0, 1.0);
    let time_str = format_remaining_ceil(rem);
    let main_act = if finished { HitAction::TimerRepeat } else { HitAction::TimerToggle };

    if w.w == 1 && w.h == 1 {
        let stroke = c.px(6).max(4) as f32;
        let r = (c.px(54) as f32).min(c.w.min(c.h) as f32 * 0.36).max(24.0);
        let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
        let ring_r = rect((cx - r) as i32, (cy - r) as i32, (cx + r) as i32, (cy + r) as i32);
        let mv = vis(0);
        if mv.hover_t > 0.05 || mv.pressed {
            c.fill_circle(cx, cy, r - stroke * 0.5, tokens::argb(OLED_AMBER_RGB, if mv.pressed { 36 } else { (mv.hover_t * 22.0).round() as u8 }));
        }
        c.stroke_arc(cx, cy, r, stroke, 0.0, 360.0, tokens::argb(OLED_AMBER_RGB, 42));
        if frac > 0.0 {
            c.stroke_arc(cx, cy, r, stroke + 2.0, -90.0, 360.0 * frac, tokens::argb(ring_rgb, 64));
            c.stroke_arc(cx, cy, r, stroke, -90.0, 360.0 * frac, tokens::argb(ring_rgb, 255));
        }
        draw_play_pause_glyph(c, cx, cy - c.px(13) as f32, c.px(14) as f32, t.running, tokens::argb(OLED_AMBER_RGB, 255));
        let ts_px = c.px(if time_str.len() > 5 { 14 } else { 19 });
        c.draw_text(&time_str, rect((cx - r * 0.85) as i32, cy as i32 - c.px(1), (cx + r * 0.85) as i32, cy as i32 + c.px(24)), ts_px, 700, OLED_TEXT_RGB, CENTER_VCENTER);
        hits.push(HitRegion { rect: ring_r, action: main_act });

        let rst_sz = c.px(24);
        let pad = c.px(10);
        let rst_r = rect(c.w - pad - rst_sz, pad, c.w - pad, pad + rst_sz);
        let rv = vis(hits.len());
        if card_hovered || rv.hover_t > 0.05 || rv.focused || rv.pressed {
            let a = if rv.pressed { 85 } else { 28u8.saturating_add((rv.hover_t * 36.0).round() as u8) };
            c.fill_round_rect(rst_r.left as f32, rst_r.top as f32, rst_sz as f32, rst_sz as f32, c.px(7) as f32, tokens::argb(0xFFFFFF, a));
            c.draw_text("\u{21BA}", rst_r, c.px(13), 500, OLED_TEXT_RGB, CENTER_VCENTER);
        }
        hits.push(HitRegion { rect: rst_r, action: HitAction::TimerReset });
        return hits;
    }

    let pad = c.px(14);
    let r = (c.h as f32 * 0.34).max(20.0);
    let stroke = c.px(6).max(4) as f32;
    let (cx, cy) = (pad as f32 + r + c.px(8) as f32, c.h as f32 * 0.5);
    c.stroke_arc(cx, cy, r, stroke, 0.0, 360.0, tokens::argb(OLED_AMBER_RGB, 42));
    if frac > 0.0 {
        c.stroke_arc(cx, cy, r, stroke + 2.5, -90.0, 360.0 * frac, tokens::argb(ring_rgb, 62));
        c.stroke_arc(cx, cy, r, stroke, -90.0, 360.0 * frac, tokens::argb(ring_rgb, 255));
    }
    c.draw_text(&time_str, rect((cx - r * 0.9) as i32, (cy - c.px(14) as f32) as i32, (cx + r * 0.9) as i32, (cy + c.px(14) as f32) as i32), c.px(if time_str.len() > 5 { 13 } else { 20 }), 700, OLED_TEXT_RGB, CENTER_VCENTER);

    let btn_l = (cx + r + c.px(18) as f32) as i32;
    let main_r = rect(btn_l, pad + c.px(12), c.w - pad, pad + c.px(44));
    let mv = vis(hits.len());
    let start_bg = if mv.pressed { 0xE08600 } else { OLED_AMBER_RGB };
    c.fill_round_rect(main_r.left as f32, main_r.top as f32, (main_r.right - main_r.left) as f32, (main_r.bottom - main_r.top) as f32, c.px(16) as f32, tokens::argb(start_bg, 255));
    let lbl = if finished { t!("Повторить", "Repeat", tw: "重複") } else if t.running { t!("Пауза", "Pause", tw: "暫停") } else { t!("Старт", "Start", tw: "開始") };
    c.draw_text(lbl, main_r, c.px(12), 700, 0x0B0C0E, CENTER_VCENTER);
    hits.push(HitRegion { rect: main_r, action: main_act });

    let rst_r = rect(btn_l, pad + c.px(52), c.w - pad, pad + c.px(78));
    let rv = vis(hits.len());
    c.fill_round_rect(rst_r.left as f32, rst_r.top as f32, (rst_r.right - rst_r.left) as f32, (rst_r.bottom - rst_r.top) as f32, c.px(12) as f32, tokens::argb(0xFFFFFF, 22u8.saturating_add((rv.hover_t * 28.0).round() as u8)));
    c.draw_text(t!("Сброс", "Reset", tw: "重設"), rst_r, c.px(11), 600, OLED_TEXT_RGB, CENTER_VCENTER);
    hits.push(HitRegion { rect: rst_r, action: HitAction::TimerReset });

    let presets_min: [u32; 5] = [5, 10, 15, 25, 45];
    let py = c.h - pad - c.px(24);
    let gap = c.px(3);
    let pw = (c.w - pad - btn_l - gap * 4) / 5;
    for (i, m) in presets_min.iter().enumerate() {
        let px0 = btn_l + i as i32 * (pw + gap);
        let pr = rect(px0, py, px0 + pw, py + c.px(22));
        let pv = vis(hits.len());
        let active = t.duration_secs == m * 60;
        let bg = if active { tokens::argb(OLED_AMBER_RGB, 230) }
            else { tokens::argb(0xFFFFFF, 20u8.saturating_add((pv.hover_t * 28.0).round() as u8)) };
        let fg = if active { 0x0B0C0E } else { OLED_TEXT_RGB };
        c.fill_round_rect(pr.left as f32, pr.top as f32, (pr.right - pr.left) as f32, (pr.bottom - pr.top) as f32, c.px(8) as f32, bg);
        c.draw_text(&tf!("{}", "{}", tw: "{}", m), pr, c.px(10), 600, fg, CENTER_VCENTER);
        hits.push(HitRegion { rect: pr, action: HitAction::TimerPreset(m * 60) });
    }
    hits
}
