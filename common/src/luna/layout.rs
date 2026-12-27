//! Pure DIP layout math for Luna grid, widgets, clock card, status capsule, and dual-edge work areas.
use super::schema_widget::{Anchor, RIGHT_COLS, WidgetInstance};
use super::tokens::{BOTTOM_RESERVE, SYS_CAP_H, SYS_CAP_RIGHT, SYS_CAP_TOP, TOP_RESERVE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSpec {
    pub cell: i32,
    pub gap: i32,
    pub edge: i32,
    pub top: i32,
    pub compact: bool,
}

/// Computes the Luna grid parameters for a monitor's logical size in DIP (TZ §02).
pub fn grid_spec(mon_w_dip: i32, mon_h_dip: i32) -> GridSpec {
    let w = mon_w_dip.max(0);
    let h = mon_h_dip.max(0);
    let (top, bottom, edge, gap) = if h >= 1000 { (100, 96, 24, 16) } else { (64, 80, 16, 12) };
    let center_min = if w < 1440 { (w as i64 * 32) / 100 } else { (w as i64 * 40) / 100 };
    let by_h = (h as i64 - top as i64 - bottom as i64 - 4 * gap as i64) / 5;
    let by_w = (w as i64 - 2 * edge as i64 - center_min - 3 * gap as i64) / 5;
    let raw = 164_i64.min(by_h).min(by_w);
    if raw >= 128 {
        GridSpec { cell: raw as i32, gap, edge, top, compact: false }
    } else {
        GridSpec { cell: 128, gap: 12, edge: 16, top: 64, compact: true }
    }
}

/// Scales a DIP value to physical pixels at `dpi` (falling back to 96 if `dpi == 0`), rounding half away from zero.
pub fn dip_to_px(dip: i32, dpi: u32) -> i32 {
    let d = if dpi == 0 { 96 } else { dpi } as i64;
    let num = dip as i64 * d;
    let rounded = if num >= 0 { (num + 48) / 96 } else { (num - 48) / 96 };
    rounded.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

fn px_to_dip(px: i32, dpi: u32) -> i32 {
    let d = if dpi == 0 { 96 } else { dpi } as i64;
    ((px as i64 * 96 + d / 2) / d).max(0) as i32
}

/// Returns `[x, y, width, height]` in DIP for `w` on a logical monitor of `(mon_w_dip, mon_h_dip)`, clamped inside bounds.
pub fn widget_rect_dip(mon_w_dip: i32, mon_h_dip: i32, w: &WidgetInstance) -> [i32; 4] {
    let mw = mon_w_dip.max(0);
    let mh = mon_h_dip.max(0);
    let g = grid_spec(mw, mh);
    let step = g.cell + g.gap;
    let rw = w.w as i32 * g.cell + w.w.saturating_sub(1) as i32 * g.gap;
    let rh = w.h as i32 * g.cell + w.h.saturating_sub(1) as i32 * g.gap;
    let raw_x = match w.anchor {
        Anchor::Left => g.edge + w.col as i32 * step,
        Anchor::Right => {
            let right_w = RIGHT_COLS as i32 * g.cell + (RIGHT_COLS as i32 - 1) * g.gap;
            mw - g.edge - right_w + w.col as i32 * step
        }
    };
    let raw_y = g.top + w.row as i32 * step;
    let cw = rw.clamp(0, mw);
    let ch = rh.clamp(0, mh);
    let x = match w.pos_x_dip {
        Some(fx) => fx.clamp(0, (mw - cw).max(0)),
        None => raw_x.clamp(0, mw),
    };
    let y = match w.pos_y_dip {
        Some(fy) => fy.clamp(0, (mh - ch).max(0)),
        None => raw_y.clamp(0, mh),
    };
    [x, y, rw.max(0).min(mw - x), rh.max(0).min(mh - y)]
}

/// Physical `[left, top, right, bottom]` rect for `w` on monitor `mon` at `dpi` (edges rounded independently).
pub fn widget_rect_px(mon: [i32; 4], dpi: u32, w: &WidgetInstance) -> [i32; 4] {
    let mw_dip = px_to_dip((mon[2] - mon[0]).max(0), dpi);
    let mh_dip = px_to_dip((mon[3] - mon[1]).max(0), dpi);
    let [x, y, rw, rh] = widget_rect_dip(mw_dip, mh_dip, w);
    let left = (mon[0] + dip_to_px(x, dpi)).clamp(mon[0], mon[2]);
    let top = (mon[1] + dip_to_px(y, dpi)).clamp(mon[1], mon[3]);
    let right = (mon[0] + dip_to_px(x + rw, dpi)).clamp(left, mon[2]);
    let bottom = (mon[1] + dip_to_px(y + rh, dpi)).clamp(top, mon[3]);
    [left, top, right, bottom]
}

/// Physical `[left, top, right, bottom]` rect for the M1 2×1 Luna clock card, anchored top-right inside safe bounds.
pub fn clock_card_rect(mon: [i32; 4], dpi: u32) -> [i32; 4] {
    let mon_w_dip = px_to_dip((mon[2] - mon[0]).max(0), dpi);
    let mon_h_dip = px_to_dip((mon[3] - mon[1]).max(0), dpi);
    let g = grid_spec(mon_w_dip, mon_h_dip);
    let card_w = (g.cell * 2 + g.gap).min((mon_w_dip - 2 * g.edge).max(0));
    let safe_top = TOP_RESERVE.min(mon_h_dip);
    let safe_bottom = (mon_h_dip - BOTTOM_RESERVE).max(safe_top);
    let card_h = g.cell.min((safe_bottom - safe_top).max(0));
    let right_dip = (mon_w_dip - g.edge).clamp(0, mon_w_dip);
    let left_dip = (right_dip - card_w).max(0);
    let top_dip = g.top.clamp(safe_top, (safe_bottom - card_h).max(safe_top));
    let bottom_dip = (top_dip + card_h).clamp(top_dip, safe_bottom);
    [mon[0] + dip_to_px(left_dip, dpi), mon[1] + dip_to_px(top_dip, dpi), mon[0] + dip_to_px(right_dip, dpi), mon[1] + dip_to_px(bottom_dip, dpi)]
}

/// Physical `[left, top, right, bottom]` rect for the top-right status capsule (`top=0, right=20, h=40` DIP).
pub fn status_capsule_rect(mon: [i32; 4], dpi: u32, width_dip: i32) -> [i32; 4] {
    let right = (mon[2] - dip_to_px(SYS_CAP_RIGHT, dpi)).clamp(mon[0], mon[2]);
    let left = (right - dip_to_px(width_dip.max(0), dpi)).clamp(mon[0], right);
    let top = (mon[1] + dip_to_px(SYS_CAP_TOP, dpi)).clamp(mon[1], mon[3]);
    let bottom = (top + dip_to_px(SYS_CAP_H, dpi)).clamp(top, mon[3]);
    [left, top, right, bottom]
}

/// Subtracts top and bottom reserved strips from a monitor rect without inverting or leaving monitor bounds.
pub fn dual_edge_work_area(mon: [i32; 4], top_strip: i32, bottom_strip: i32) -> [i32; 4] {
    let max_h = (mon[3] - mon[1]).max(0);
    let top_s = top_strip.max(0).min(max_h);
    let bot_s = bottom_strip.max(0).min((max_h - top_s).max(0));
    [mon[0], mon[1] + top_s, mon[2], mon[3] - bot_s]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::presets::{compact_layout, preset_widgets};

    #[test]
    fn luna05_and_aurora_match_exact_expected_rects_at_1080p() {
        let luna_expected = [
            ("angel", [24, 100, 344, 344]), ("crown", [384, 100, 164, 164]), ("wings", [384, 280, 164, 164]),
            ("beard", [24, 460, 344, 164]), ("back", [384, 460, 164, 164]), ("notes", [24, 640, 344, 344]),
            ("resources", [384, 640, 164, 164]), ("timer", [384, 820, 164, 164]), ("lyrics", [1552, 100, 344, 164]),
            ("calendar", [1552, 280, 344, 344]), ("weather", [1552, 640, 344, 344]),
        ];
        let luna = preset_widgets("luna05");
        for (id, exp) in luna_expected {
            let w = luna.iter().find(|w| w.id == id).unwrap();
            assert_eq!(widget_rect_dip(1920, 1080, w), exp, "luna05 {id}");
        }
        let aurora_expected = [
            ("weather", [24, 100, 164, 164]), ("clock", [204, 100, 164, 164]),
            ("track", [24, 280, 344, 164]), ("watch", [1732, 100, 164, 164]), ("disc", [1552, 280, 344, 344]),
        ];
        let aurora = preset_widgets("aurora");
        for (id, exp) in aurora_expected {
            let w = aurora.iter().find(|w| w.id == id).unwrap();
            assert_eq!(widget_rect_dip(1920, 1080, w), exp, "aurora {id}");
        }
    }

    #[test]
    fn widgets_stay_in_bounds_across_resolutions_and_negative_monitors() {
        let base = preset_widgets("luna05");
        for (mw, mh) in [(1366, 768), (1280, 800), (1280, 720), (2560, 1440), (3840, 2160), (3440, 1440)] {
            let list = if grid_spec(mw, mh).compact { compact_layout(&base, 0) } else { base.clone() };
            for w in &list {
                if !w.visible { continue; }
                let [x, y, rw, rh] = widget_rect_dip(mw, mh, w);
                assert!(x >= 0 && y >= 0 && x + rw <= mw && y + rh <= mh, "{mw}x{mh} {}: {x},{y},{rw},{rh}", w.id);
            }
        }
        let neg = widget_rect_px([-1920, -100, 0, 980], 144, &base[0]);
        assert!(neg[0] >= -1920 && neg[2] <= 0 && neg[1] >= -100 && neg[3] <= 980 && neg[0] < neg[2] && neg[1] < neg[3]);
    }

    #[test]
    fn existing_grid_capsule_and_workarea_math_unchanged() {
        assert_eq!(grid_spec(1920, 1080), GridSpec { cell: 164, gap: 16, edge: 24, top: 100, compact: false });
        assert_eq!(grid_spec(1536, 864), GridSpec { cell: 134, gap: 12, edge: 16, top: 64, compact: false });
        assert_eq!(grid_spec(1280, 720), GridSpec { cell: 128, gap: 12, edge: 16, top: 64, compact: true });
        assert_eq!(dip_to_px(100, 0), 100);
        assert_eq!(dip_to_px(164, 120), 205);
        assert_eq!(clock_card_rect([0, 0, 1920, 1080], 96), [1552, 100, 1896, 264]);
        assert_eq!(status_capsule_rect([0, 0, 1920, 1080], 96, 220), [1680, 0, 1900, 40]);
        assert_eq!(dual_edge_work_area([0, 0, 1920, 1080], 64, 80), [0, 64, 1920, 1000]);
        assert_eq!(dual_edge_work_area([0, 0, 800, 100], 500, 500), [0, 100, 800, 100]);
    }
}
