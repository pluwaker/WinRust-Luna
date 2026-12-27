//! Custom builder template widget renderer (`Custom`, dot-clock glyphs, bindings, action hits — `B13`).
use winrust_common::{
    luna::{
        WidgetInstance,
        builder::{self, CustomTemplate, LayerAction, LayerBinding, LayerKind, TemplateLayer},
        media::MediaSnapshot,
        tokens,
    },
    t,
};
use windows_sys::Win32::{
    Foundation::{RECT, SYSTEMTIME},
    Graphics::Gdi::{DT_CENTER, DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER},
    System::SystemInformation::GetLocalTime,
};

use super::{
    super::data::{calendar, sysmon::SysSnapshot},
    state::{HitAction, HitRegion},
    surface::{Canvas, Palette},
};

const C_MID: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn dot_glyph(ch: char) -> [u8; 5] {
    // 5 rows x 3 bits (MSB left)
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        _ => [0; 5],
    }
}

fn draw_dot_clock(c: &Canvas, pal: &Palette, lr: RECT, text: &str) {
    let cols = (text.chars().count() as i32 * 4 - 1).max(1) as f32;
    let rows = 5.0f32;
    let rw = (lr.right - lr.left).max(10) as f32;
    let rh = (lr.bottom - lr.top).max(10) as f32;
    let step = (rw / cols).min(rh / rows).max(2.0);
    let r = (step * 0.36).max(1.2);
    let ox = lr.left as f32 + (rw - step * cols) * 0.5;
    let oy = lr.top as f32 + (rh - step * rows) * 0.5;
    for (ci, ch) in text.chars().enumerate() {
        let bits = dot_glyph(ch);
        for (row, mask) in bits.iter().enumerate() {
            for bit in 0..3 {
                let on = (mask & (1 << (2 - bit))) != 0;
                let cx = ox + (ci as f32 * 4.0 + bit as f32 + 0.5) * step;
                let cy = oy + (row as f32 + 0.5) * step;
                let argb = if on { tokens::argb(pal.accent, 255) } else { tokens::argb(pal.fg, 22) };
                c.fill_circle(cx, cy, r, argb);
            }
        }
    }
}

fn resolve_binding(
    layer: &TemplateLayer,
    snap: Option<&MediaSnapshot>,
    sys: &SysSnapshot,
    timer_rem: &str,
    weather_temp: Option<f64>,
) -> String {
    let mut tm = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut tm); }
    match layer.binding {
        LayerBinding::StaticText => layer.text.clone(),
        LayerBinding::TimeHm => format!("{:02}:{:02}", tm.wHour, tm.wMinute),
        LayerBinding::DateShort => {
            let (y, m, d) = calendar::today_ymd();
            format!("{d:02}.{m:02}.{y}")
        }
        LayerBinding::TrackTitle => snap.map(|s| s.title.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()),
        LayerBinding::TrackArtist => snap.map(|s| s.artist.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()),
        LayerBinding::CpuPct => sys.cpu_pct.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into()),
        LayerBinding::MemPct => sys.mem_pct.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into()),
        LayerBinding::TimerRemain => if timer_rem.is_empty() { "—".into() } else { timer_rem.to_string() },
        LayerBinding::WeatherTemp => weather_temp.map(|t| format!("{:.0}°", t.round())).unwrap_or_else(|| "—".into()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_custom(
    c: &Canvas,
    pal: &Palette,
    inst: &WidgetInstance,
    snap: Option<&MediaSnapshot>,
    sys: &SysSnapshot,
    timer_rem: &str,
    weather_temp: Option<f64>,
) -> Vec<HitRegion> {
    let id = inst.content_id.trim();
    let tpl = if id.is_empty() || id == "dot-clock" {
        builder::load_template("dot-clock").unwrap_or_else(|_| builder::default_dot_clock_template())
    } else {
        match builder::load_template(id) {
            Ok(t) => t,
            Err(_) => {
                c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
                c.draw_text(
                    t!("Шаблон не найден", "Template missing", tw: "找不到範本"),
                    rect(10, 10, c.w - 10, c.h - 10),
                    c.px(11),
                    500,
                    pal.muted,
                    C_MID,
                );
                return Vec::new();
            }
        }
    };
    render_custom_template(c, pal, inst, &tpl, snap, sys, timer_rem, weather_temp)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_custom_template(
    c: &Canvas,
    pal: &Palette,
    _inst: &WidgetInstance,
    tpl: &CustomTemplate,
    snap: Option<&MediaSnapshot>,
    sys: &SysSnapshot,
    timer_rem: &str,
    weather_temp: Option<f64>,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    for layer in &tpl.layers {
        let [bx, by, bw, bh] = layer.bounds;
        let lr = rect(
            (c.w as u64 * bx as u64 / 1000) as i32,
            (c.h as u64 * by as u64 / 1000) as i32,
            (c.w as u64 * (bx + bw) as u64 / 1000) as i32,
            (c.h as u64 * (by + bh) as u64 / 1000) as i32,
        );
        let text = resolve_binding(layer, snap, sys, timer_rem, weather_temp);
        match layer.kind {
            LayerKind::DotClock => draw_dot_clock(c, pal, lr, &text),
            LayerKind::Text => c.draw_text(&text, lr, c.px(12).max(10), 600, pal.fg, C_MID),
            LayerKind::Shape => c.fill_round_rect(lr.left as f32, lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, c.px(8) as f32, tokens::argb(pal.accent, 42)),
            LayerKind::Progress => {
                let pct = match layer.binding {
                    LayerBinding::CpuPct => sys.cpu_pct.unwrap_or(0) as f32 / 100.0,
                    LayerBinding::MemPct => sys.mem_pct.unwrap_or(0) as f32 / 100.0,
                    _ => 0.45,
                }.clamp(0.0, 1.0);
                let rw = (lr.right - lr.left).max(4) as f32;
                let rh = (lr.bottom - lr.top).clamp(4, 14) as f32;
                let y = lr.top as f32 + ((lr.bottom - lr.top) as f32 - rh) * 0.5;
                c.fill_round_rect(lr.left as f32, y, rw, rh, rh * 0.5, tokens::argb(0xFFFFFF, 34));
                c.fill_round_rect(lr.left as f32, y, (rw * pct).max(rh), rh, rh * 0.5, tokens::argb(pal.accent, 235));
            }
            LayerKind::Action => {
                c.fill_round_rect(lr.left as f32, lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, c.px(8) as f32, tokens::argb(pal.accent, 215));
                c.draw_text(&text, lr, c.px(11), 600, pal.on_accent, C_MID);
            }
        }
        if layer.action != LayerAction::None {
            hits.push(HitRegion { rect: lr, action: HitAction::CustomAction(layer.action) });
        }
    }
    hits
}
