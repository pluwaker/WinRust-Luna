//! Renderers for `Photo`, `CpuMemory`, and `Timer` Luna widget cards.
use winrust_common::{luna::{WidgetInstance, store::TimerState, tokens}, t};
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::PointF}};

use super::{
    super::data::{photo_cache::{self, PhotoKey, PhotoStatus}, sysmon},
    host_counters,
    render_sys_timer,
    state::{HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
};

const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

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

pub(crate) fn render_cpu_memory(c: &Canvas, pal: &Palette, w: &WidgetInstance) {
    let snap = sysmon::snapshot();
    render_sys_timer::render_cpu_memory_snap(c, pal, w, &snap);
}

#[cfg(test)]
pub(crate) fn render_cpu_memory_snap(c: &Canvas, pal: &Palette, w: &WidgetInstance, snap: &sysmon::SysSnapshot) {
    render_sys_timer::render_cpu_memory_snap(c, pal, w, snap);
}

#[allow(dead_code)]
pub(crate) fn render_timer(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState,
    card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    render_sys_timer::render_timer(c, pal, w, t, card_hovered, vis)
}

pub(crate) fn render_timer_with_frac(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, t: &TimerState,
    ring_frac: f32, card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    render_sys_timer::render_timer_with_frac(c, pal, w, t, ring_frac, card_hovered, vis)
}
