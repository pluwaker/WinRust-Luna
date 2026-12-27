//! Renderers for `Month`, `Clock`, and `AnalogClock` Luna widget cards.
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::luna::{WidgetInstance, tokens};
use windows_sys::Win32::{
    Foundation::{RECT, SYSTEMTIME},
    Globalization::GetDateFormatW,
    Graphics::Gdi::*,
    System::SystemInformation::GetLocalTime,
};

use super::{
    super::data::calendar,
    state::{CalendarState, HitAction, HitRegion, HitVisual},
    surface::{Canvas, Palette},
};

const LEFT_VCENTER: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const CENTER_VCENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
const DATE_SHORTDATE: u32 = 1;
const LOCALE_USER_DEFAULT: u32 = 0x0400;
const OTHER_MONTH_RGB: u32 = 0x7A7C86;

fn rect(l: i32, t_: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t_, right: r.max(l + 1), bottom: b.max(t_ + 1) }
}

fn local_time() -> SYSTEMTIME {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    st
}

fn short_date(st: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 48];
    let n = unsafe { GetDateFormatW(LOCALE_USER_DEFAULT, DATE_SHORTDATE, st, std::ptr::null(), buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())])
    } else {
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
    }
}

pub(crate) fn render_month(
    c: &Canvas, pal: &Palette, w: &WidgetInstance, cal: &CalendarState,
    card_hovered: bool, vis: impl Fn(usize) -> HitVisual,
) -> Vec<HitRegion> {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let mut hits = Vec::new();
    let pad = c.px(16);
    let today = cal.last_today;
    let (vy, vm) = cal.viewed;
    let grid = calendar::month_grid(vy, vm, cal.monday_first);

    if w.w == 1 && w.h == 1 {
        c.draw_text(calendar::month_name(today.1), rect(pad, pad, c.w - pad, pad + c.px(22)), c.px(12), 600, pal.today, CENTER_VCENTER);
        c.draw_text(&today.2.to_string(), rect(pad, pad + c.px(20), c.w - pad, c.h - pad), c.px(48), 600, pal.fg, CENTER_VCENTER);
        return hits;
    }

    let hdr_h = c.px(28);
    let nav_w = c.px(24);
    let next_r = rect(c.w - pad - nav_w, pad, c.w - pad, pad + hdr_h);
    let prev_r = rect(next_r.left - c.px(4) - nav_w, pad, next_r.left - c.px(4), pad + hdr_h);
    // Pre-reserve arrow space so left-aligned Month + Year never shifts on hover.
    let title_r = rect(pad, pad, prev_r.left - c.px(6), pad + hdr_h);
    let month_s = calendar::month_name(vm);
    let year_s = vy.to_string();
    let hdr_px = c.px(20);
    let month_w = c.measure_text_width(month_s, hdr_px, 600).min(title_r.right - title_r.left);
    c.draw_text(month_s, rect(title_r.left, title_r.top, title_r.left + month_w + c.px(4), title_r.bottom), hdr_px, 600, pal.today, LEFT_VCENTER);
    let year_l = title_r.left + month_w + c.px(6);
    if year_l < title_r.right {
        c.draw_text(&year_s, rect(year_l, title_r.top, title_r.right, title_r.bottom), hdr_px, 400, pal.muted, LEFT_VCENTER);
    }

    let pv = vis(0);
    let nv = vis(1);
    let show_arrows = card_hovered || pv.hover_t > 0.05 || nv.hover_t > 0.05 || pv.focused || nv.focused || pv.pressed || nv.pressed;
    if show_arrows {
        for (r, v, glyph) in [(prev_r, pv, "\u{2039}"), (next_r, nv, "\u{203A}")] {
            if v.hover_t > 0.05 || v.pressed || v.focused {
                let a = if v.pressed { 58 } else { 28u8.saturating_add((v.hover_t * 20.0).round() as u8) };
                c.fill_round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, c.px(6) as f32, tokens::argb(0xFFFFFF, a));
            }
            c.draw_text(glyph, r, c.px(18), 500, if v.hover_t > 0.2 { pal.fg } else { pal.muted }, CENTER_VCENTER);
        }
    }
    hits.push(HitRegion { rect: prev_r, action: HitAction::CalPrev });
    hits.push(HitRegion { rect: next_r, action: HitAction::CalNext });
    hits.push(HitRegion { rect: title_r, action: HitAction::CalHome });

    let dow_y = pad + hdr_h + c.px(8);
    let dow_h = c.px(18);
    let grid_w = (c.w - pad * 2).max(7);
    let col_w = grid_w as f32 / 7.0;
    for i in 0..7 {
        let x0 = pad + (i as f32 * col_w).round() as i32;
        let x1 = pad + ((i + 1) as f32 * col_w).round() as i32;
        c.draw_text(calendar::weekday_short(i, cal.monday_first), rect(x0, dow_y, x1, dow_y + dow_h), c.px(12), 500, pal.muted, CENTER_VCENTER);
    }

    let rows: Vec<[calendar::DayCell; 7]> = if w.h == 1 {
        let t_grid = calendar::month_grid(today.0, today.1, cal.monday_first);
        calendar::week_row(&t_grid, today.0, today.1, today.2).into_iter().collect()
    } else {
        grid.rows
    };
    let body_y = dow_y + dow_h + c.px(4);
    let body_h = (c.h - pad - body_y).max(1);
    let count = rows.len().max(1);
    // Compact 39 DIP step for <= 5 weeks (not stretched over blank card bottom); shrink cleanly for 6-week May 2027.
    let row_h = if count <= 5 {
        (body_h as f32 / count as f32).min(c.px(39) as f32)
    } else {
        body_h as f32 / count as f32
    };
    let today_r = (c.px(16) as f32).min(col_w.min(row_h) * 0.48).max(10.0);
    for (ri, row) in rows.iter().enumerate() {
        let y0 = body_y + (ri as f32 * row_h).round() as i32;
        let y1 = body_y + ((ri + 1) as f32 * row_h).round() as i32;
        for (ci, cell) in row.iter().enumerate() {
            let x0 = pad + (ci as f32 * col_w).round() as i32;
            let x1 = pad + ((ci + 1) as f32 * col_w).round() as i32;
            let is_today = cell.year == today.0 && cell.month == today.1 && cell.day == today.2;
            if is_today {
                c.fill_circle((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5, today_r, tokens::argb(pal.today, 255));
            }
            let color = if is_today { 0xFFFFFF } else if cell.in_month { pal.fg } else { OTHER_MONTH_RGB };
            c.draw_text(&cell.day.to_string(), rect(x0, y0, x1, y1), c.px(14), if is_today { 700 } else { 500 }, color, CENTER_VCENTER);
        }
    }
    hits
}

pub(crate) fn render_clock(c: &Canvas, pal: &Palette) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let st = local_time();
    let pad = c.px(12);
    c.draw_text(&format!("{:02}:{:02}", st.wHour, st.wMinute), rect(pad, c.h / 2 - c.px(32), c.w - pad, c.h / 2 + c.px(14)), c.px(42).min(c.h / 3), 600, pal.fg, CENTER_VCENTER);
    c.draw_text(&short_date(&st), rect(pad, c.h / 2 + c.px(14), c.w - pad, c.h / 2 + c.px(34)), c.px(12), 400, pal.muted, CENTER_VCENTER);
}

pub(crate) fn render_analog_clock(c: &Canvas, pal: &Palette) {
    c.draw_card_bg(pal, tokens::WIDGET_RADIUS);
    let st = local_time();
    let (cx, cy) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
    let r = (c.w.min(c.h) as f32 * 0.40).max(20.0);
    c.stroke_arc(cx, cy, r, c.px(2).max(1) as f32, 0.0, 360.0, tokens::argb(0xFFFFFF, 44));
    for i in 0..12 {
        let ang = (i as f32 * 30.0 - 90.0).to_radians();
        let (inner, outer) = (r * if i % 3 == 0 { 0.80 } else { 0.88 }, r * 0.96);
        c.draw_line(cx + inner * ang.cos(), cy + inner * ang.sin(), cx + outer * ang.cos(), cy + outer * ang.sin(), if i % 3 == 0 { 2.0 } else { 1.0 }, tokens::argb(pal.muted, 180));
    }
    let min_f = st.wMinute as f32 + st.wSecond as f32 / 60.0;
    let hr_ang = ((st.wHour % 12) as f32 * 30.0 + min_f * 0.5 - 90.0).to_radians();
    let min_ang = (min_f * 6.0 - 90.0).to_radians();
    c.draw_line(cx, cy, cx + r * 0.50 * hr_ang.cos(), cy + r * 0.50 * hr_ang.sin(), c.px(3).max(2) as f32, tokens::argb(pal.fg, 255));
    c.draw_line(cx, cy, cx + r * 0.74 * min_ang.cos(), cy + r * 0.74 * min_ang.sin(), c.px(2).max(2) as f32, tokens::argb(pal.fg, 235));
    c.fill_circle(cx, cy, c.px(4).max(3) as f32, tokens::argb(pal.accent, 255));
}
