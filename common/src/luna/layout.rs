//! Pure DIP layout math for Luna grid, clock card, status capsule, and dual-edge work areas.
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
    [
        mon[0] + dip_to_px(left_dip, dpi),
        mon[1] + dip_to_px(top_dip, dpi),
        mon[0] + dip_to_px(right_dip, dpi),
        mon[1] + dip_to_px(bottom_dip, dpi),
    ]
}

/// Physical `[left, top, right, bottom]` rect for the top-right status capsule (`top=12, right=20, h=40` DIP).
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

    #[test]
    fn grid_spec_matches_tz_reference_scales() {
        assert_eq!(
            grid_spec(1920, 1080),
            GridSpec { cell: 164, gap: 16, edge: 24, top: 100, compact: false }
        );
        assert_eq!(
            grid_spec(1536, 864),
            GridSpec { cell: 134, gap: 12, edge: 16, top: 64, compact: false }
        );
        assert_eq!(
            grid_spec(1280, 720),
            GridSpec { cell: 128, gap: 12, edge: 16, top: 64, compact: true }
        );
    }

    #[test]
    fn dip_to_px_rounds_and_falls_back_on_zero_dpi() {
        assert_eq!(dip_to_px(100, 0), 100);
        assert_eq!(dip_to_px(100, 96), 100);
        assert_eq!(dip_to_px(164, 120), 205);
        assert_eq!(dip_to_px(12, 144), 18);
        assert_eq!(dip_to_px(1, 120), 1);
        assert_eq!(dip_to_px(3, 120), 4);
        assert_eq!(dip_to_px(-12, 144), -18);
    }

    #[test]
    fn clock_card_rect_stays_inside_safe_area_across_dpis_and_offsets() {
        assert_eq!(clock_card_rect([0, 0, 1920, 1080], 96), [1552, 100, 1896, 264]);
        let r125 = clock_card_rect([0, 0, 1920, 1080], 120);
        assert_eq!(r125, [1550, 80, 1900, 248]);
        assert!(r125[1] >= dip_to_px(TOP_RESERVE, 120));
        assert!(r125[3] <= 1080 - dip_to_px(BOTTOM_RESERVE, 120));

        // Negative secondary monitor origin at 150% DPI.
        let neg = clock_card_rect([-1920, -100, 0, 980], 144);
        assert!(neg[0] >= -1920 && neg[2] <= 0);
        assert!(neg[1] >= -100 + dip_to_px(TOP_RESERVE, 144));
        assert!(neg[3] <= 980 - dip_to_px(BOTTOM_RESERVE, 144));
        assert!(neg[0] < neg[2] && neg[1] < neg[3]);

        // Degenerate tiny monitor never inverts.
        let tiny = clock_card_rect([10, 20, 80, 90], 96);
        assert!(tiny[0] >= 10 && tiny[2] <= 80 && tiny[0] <= tiny[2]);
        assert!(tiny[1] >= 20 && tiny[3] <= 90 && tiny[1] <= tiny[3]);
    }

    #[test]
    fn status_capsule_rect_anchors_top_right() {
        assert_eq!(status_capsule_rect([0, 0, 1920, 1080], 96, 220), [1680, 12, 1900, 52]);
        assert_eq!(status_capsule_rect([0, 0, 1920, 1080], 144, 200), [1590, 18, 1890, 78]);
        let clamped = status_capsule_rect([0, 0, 100, 30], 96, 220);
        assert!(clamped[0] >= 0 && clamped[2] <= 100 && clamped[0] <= clamped[2]);
        assert!(clamped[1] >= 0 && clamped[3] <= 30 && clamped[1] <= clamped[3]);
    }

    #[test]
    fn dual_edge_work_area_clamps_without_inverting() {
        assert_eq!(dual_edge_work_area([0, 0, 1920, 1080], 64, 80), [0, 64, 1920, 1000]);
        assert_eq!(dual_edge_work_area([-1920, 0, 0, 1080], -10, 80), [-1920, 0, 0, 1000]);
        let collapsed = dual_edge_work_area([0, 100, 800, 200], 80, 80);
        assert_eq!(collapsed, [0, 180, 800, 180]);
        let over = dual_edge_work_area([0, 0, 800, 100], 500, 500);
        assert_eq!(over, [0, 100, 800, 100]);
    }
}
