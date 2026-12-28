//! Unit tests verifying curved-corner optical lens refraction and flat-edge SDF geometry.

use super::glass_lens::{LensStyle, render_lens, rounded_box_sdf};

#[test]
fn sdf_reports_flat_top_for_notch_and_curved_normals_at_corners() {
    let (d_top, nx, ny) = rounded_box_sdf(100.0, 0.5, 200.0, 60.0, 20.0, true);
    assert!(d_top < 0.0 && nx.abs() < 1e-4 && ny < -0.9);

    let (d_corner, cx, cy) = rounded_box_sdf(12.0, 12.0, 200.0, 120.0, 28.0, false);
    assert!(d_corner.is_finite());
    assert!(cx < -0.4 && cy < -0.4, "top-left corner normal must point diagonally outward: ({cx},{cy})");
}

#[test]
fn corner_pixels_refract_and_bend_straight_grid_lines() {
    let (w, h, m) = (240i32, 140i32, 24i32);
    let (bw, bh) = (w + m * 2, h + m * 2);
    let mut bg = vec![0u32; (bw * bh) as usize];
    for y in 0..bh {
        for x in 0..bw {
            let line = (x % 16 < 2) || (y % 16 < 2);
            bg[(y * bw + x) as usize] = if line { 0xFF_F0F4FF } else { 0xFF_1C2438 };
        }
    }
    let style = LensStyle::widget_glass();
    let mut dst = vec![0u32; (w * h) as usize];
    render_lens(&mut dst, w, h, &bg, bw, bh, m, 32.0, false, &style);

    // Compare refracted output against an unrefracted (refract_px = 0) flat tint control at a corner pixel near the rim.
    let flat_style = LensStyle { refract_px: 0.0, dispersion: 0.0, rim_strength: 0.0, ..style };
    let mut flat = vec![0u32; (w * h) as usize];
    render_lens(&mut flat, w, h, &bg, bw, bh, m, 32.0, false, &flat_style);

    let mut diff_sum = 0u64;
    for y in 8..34 {
        for x in 8..34 {
            let p1 = dst[(y * w + x) as usize];
            let p2 = flat[(y * w + x) as usize];
            if (p1 >> 24) > 200 {
                let dr = ((p1 >> 16) & 255).abs_diff((p2 >> 16) & 255) as u64;
                let dg = ((p1 >> 8) & 255).abs_diff((p2 >> 8) & 255) as u64;
                let db = (p1 & 255).abs_diff(p2 & 255) as u64;
                diff_sum += dr + dg + db;
            }
        }
    }
    assert!(diff_sum > 2_000, "curved corner must visibly refract grid pixels relative to flat fill, diff={diff_sum}");
}
