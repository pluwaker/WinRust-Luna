//! Unit tests verifying PSD dark glass pill bevel, refraction, neutral dispersion, and edge-clamped SDF geometry.

use super::glass_lens::{LensStyle, capture_bounds, render_lens, render_lens_at, render_lens_at_edges, rounded_box_sdf};

fn lum(px: u32) -> f32 {
    (((px >> 16) & 255) as f32 + ((px >> 8) & 255) as f32 + (px & 255) as f32) / 3.0
}

#[test]
fn sdf_reports_open_top_for_notch_and_curved_normals_at_corners() {
    let (d_top, _, _) = rounded_box_sdf(100.0, 0.5, 200.0, 60.0, 20.0, true);
    assert!(-d_top > 20.0, "open top notch must treat top center as deep interior, got d={d_top}");

    let (d_left, lnx, lny) = rounded_box_sdf(0.5, 0.5, 200.0, 60.0, 20.0, true);
    assert!((d_left + 0.5).abs() < 1e-4 && lnx < -0.9 && lny.abs() < 1e-4);

    let (d_bot, bnx, bny) = rounded_box_sdf(100.0, 59.5, 200.0, 60.0, 20.0, true);
    assert!((d_bot + 0.5).abs() < 1e-4 && bnx.abs() < 1e-4 && bny > 0.9);

    let (w, h, m) = (200i32, 60i32, 16i32);
    let (bw, bh) = (w + m * 2, h + m * 2);
    let bg = vec![0xFF_0B0B0Du32; (bw * bh) as usize];
    let mut flush = vec![0u32; (w * h) as usize];
    let mut float = vec![0u32; (w * h) as usize];
    render_lens(&mut flush, w, h, &bg, bw, bh, m, 20.0, true, &LensStyle::capsule());
    render_lens(&mut float, w, h, &bg, bw, bh, m, 20.0, false, &LensStyle::capsule());
    assert!(lum(flush[(w / 2) as usize]) < 45.0, "flush notch must omit top hairline");
    assert!(lum(flush[((h / 2) * w) as usize]) > 90.0, "flush notch must keep left rim");
    assert!(lum(flush[((h - 1) * w + w / 2) as usize]) > 90.0, "flush notch must keep bottom rim");
    assert!(lum(float[(w / 2) as usize]) > 120.0, "floating pill must draw top hairline");

    let (d_corner, cx, cy) = rounded_box_sdf(12.0, 12.0, 200.0, 120.0, 28.0, false);
    assert!(d_corner.is_finite());
    assert!(cx < -0.4 && cy < -0.4, "top-left corner normal must point diagonally outward: ({cx},{cy})");
}

#[test]
fn open_bottom_omits_bottom_rim_for_wavy_island() {
    let (w, h, m) = (220i32, 64i32, 16i32);
    let (bw, bh) = (w + m * 2, h + m * 2);
    let bg = vec![0xFF_0B0B0Du32; (bw * bh) as usize];
    let mut flush_wavy = vec![0u32; (w * h) as usize];
    let mut float_wavy = vec![0u32; (w * h) as usize];
    render_lens_at_edges(&mut flush_wavy, w, h, &bg, bw, bh, m as f32, m as f32, 20.0, true, true, &LensStyle::island());
    render_lens_at_edges(&mut float_wavy, w, h, &bg, bw, bh, m as f32, m as f32, 20.0, false, true, &LensStyle::island());
    assert!(lum(flush_wavy[((h - 1) * w + w / 2) as usize]) < 45.0, "flush wavy island must omit bottom hairline");
    assert!(lum(flush_wavy[(w / 2) as usize]) < 45.0, "flush wavy island must omit top hairline");
    assert!(lum(flush_wavy[((h / 2) * w) as usize]) > 90.0, "flush wavy island must keep left rim");
    assert!(lum(float_wavy[((h - 1) * w + w / 2) as usize]) < 45.0, "floating wavy island must omit bottom hairline");
    assert!(lum(float_wavy[(w / 2) as usize]) > 120.0, "floating wavy island must keep top hairline");
    assert!(lum(float_wavy[((h / 2) * w) as usize]) > 90.0, "floating wavy island must keep left rim");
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

    let flat_style = LensStyle { refract_px: 0.0, dispersion: 0.0, rim_strength: 0.0, ..style };
    let mut flat = vec![0u32; (w * h) as usize];
    render_lens(&mut flat, w, h, &bg, bw, bh, m, 32.0, false, &flat_style);

    let mut diff_sum = 0u64;
    for y in 8..34 {
        for x in 8..34 {
            let p1 = dst[(y * w + x) as usize];
            let p2 = flat[(y * w + x) as usize];
            if (p1 >> 24) > 200 {
                diff_sum += ((p1 >> 16) & 255).abs_diff((p2 >> 16) & 255) as u64
                    + ((p1 >> 8) & 255).abs_diff((p2 >> 8) & 255) as u64
                    + (p1 & 255).abs_diff(p2 & 255) as u64;
            }
        }
    }
    assert!(diff_sum > 2_000, "curved corner must visibly refract grid pixels relative to flat fill, diff={diff_sum}");
}

#[test]
fn capture_bounds_preserves_exact_origin_at_screen_edges() {
    let virt = [0, 0, 1920, 1080];
    let (sx, sy, bw, bh, ox, oy) = capture_bounds(760, 0, 400, 40, 20, virt);
    assert_eq!((sx, sy), (740, 0));
    assert_eq!((sx + ox, sy + oy), (760, 0));
    assert_eq!((bw, bh), (440, 60));

    let (sx, sy, bw, bh, ox, oy) = capture_bounds(460, 1022, 1000, 58, 20, virt);
    assert_eq!((sx + ox, sy + oy), (460, 1022));
    assert_eq!((bw, bh), (1040, 78));

    let (sx, sy, _bw, _bh, ox, oy) = capture_bounds(0, 200, 200, 200, 24, virt);
    assert_eq!((sx, ox), (0, 0));
    assert_eq!(sy + oy, 200);

    let mv = [-1920, -200, 3840, 1280];
    let (sx, sy, _bw, _bh, ox, oy) = capture_bounds(-1920, -200, 300, 80, 18, mv);
    assert_eq!((sx, sy, ox, oy), (-1920, -200, 0, 0));
}

#[test]
fn render_lens_at_aligns_center_pixel_when_edge_clamped() {
    let (w, h, bw, bh) = (80i32, 80i32, 100i32, 100i32);
    let mut bg = vec![0xFF_000000u32; (bw * bh) as usize];
    for y in 0..bh {
        for x in 38..42 { bg[(y * bw + x) as usize] = 0xFF_FF0000; }
    }
    let style = LensStyle { tint_rgb: 0, tint_alpha: 0, blur_radius: 1, bezel_px: 10.0, refract_px: 0.0, dispersion: 0.0, rim_strength: 0.0 };
    let mut dst = vec![0u32; (w * h) as usize];
    render_lens_at(&mut dst, w, h, &bg, bw, bh, 0.0, 0.0, 8.0, false, &style);
    let r_at_40 = (dst[(40 * w + 40) as usize] >> 16) & 255;
    let r_at_20 = (dst[(40 * w + 20) as usize] >> 16) & 255;
    assert!(r_at_40 > 180, "expected bright red stripe aligned at x=40, got {r_at_40}");
    assert!(r_at_20 < 20, "expected dark region at x=20, got {r_at_20}");
}

#[test]
fn preset_styles_eliminate_rainbow_dispersion_and_stay_neutral() {
    for style in [LensStyle::widget_glass(), LensStyle::widget_oled(), LensStyle::capsule(), LensStyle::dock(0x0E0F12, 160), LensStyle::island()] {
        assert!(style.dispersion <= 0.03, "expected neutral dispersion <= 0.03, got {}", style.dispersion);
    }
    let (w, h, m) = (180i32, 64i32, 16i32);
    let (bw, bh) = (w + m * 2, h + m * 2);
    let mut bg = vec![0u32; (bw * bh) as usize];
    for y in 0..bh {
        for x in 0..bw {
            bg[(y * bw + x) as usize] = if (x / 6) % 2 == 0 { 0xFF_E6E6E6 } else { 0xFF_121212 };
        }
    }
    let mut dst = vec![0u32; (w * h) as usize];
    render_lens(&mut dst, w, h, &bg, bw, bh, m, 32.0, false, &LensStyle::capsule());
    let max_chroma = dst.iter().filter(|&&p| (p >> 24) > 200).map(|&p| {
        let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
        r.max(g).max(b) - r.min(g).min(b)
    }).max().unwrap_or(0);
    assert!(max_chroma <= 8, "expected pure neutral dark glass with no rainbow fringes, max_chroma={max_chroma}");
}

#[test]
fn psd_pill_rim_has_hairline_groove_halo_and_subtle_upper_sheen() {
    let (w, h, m) = (260i32, 80i32, 16i32);
    let (bw, bh) = (w + m * 2, h + m * 2);
    let bg = vec![0xFF_0B0B0Du32; (bw * bh) as usize];
    let mut dst = vec![0u32; (w * h) as usize];
    render_lens(&mut dst, w, h, &bg, bw, bh, m, 40.0, false, &LensStyle::capsule());

    // Sample straight top edge at x = w/2 moving inward.
    let cx = w / 2;
    let hair = lum(dst[cx as usize]);
    let groove = lum(dst[(3 * w + cx) as usize]);
    let lip = lum(dst[(5 * w + cx) as usize]);
    let upper_mid = lum(dst[(22 * w + cx) as usize]);
    let lower_mid = lum(dst[(58 * w + cx) as usize]);

    // Top-left 45-degree corner should have a sharp bright specular glint stronger than mid-top edge.
    let tl_x = (40.0 * (1.0 - std::f32::consts::FRAC_1_SQRT_2) + 0.5) as i32;
    let tl_y = tl_x;
    let corner_glint = lum(dst[(tl_y * w + tl_x) as usize]);

    assert!(hair > 120.0, "outer silver hairline must be crisp and bright, got {hair}");
    assert!(corner_glint > hair, "top-left corner glint ({corner_glint}) must beat straight top hairline ({hair})");
    assert!(groove < hair * 0.45, "recessed inner groove ({groove}) must be darker than hairline ({hair})");
    assert!(lip > groove && lip > lower_mid, "inner bevel lip/halo ({lip}) must glow above groove ({groove}) and interior ({lower_mid})");
    assert!(upper_mid > lower_mid + 4.0 && upper_mid < 60.0, "subtle upper sheen ({upper_mid}) must stay legible above lower ({lower_mid})");
}

#[test]
fn render_lens_at_handles_odd_and_tiny_backdrops() {
    let mut dst = vec![0u32; 37 * 23];
    let bg = vec![0xFF_333333u32; 51 * 31];
    render_lens_at(&mut dst, 37, 23, &bg, 51, 31, 3.0, 2.0, 10.0, false, &LensStyle::capsule());
    assert!((dst[11 * 37 + 18] >> 24) == 255);

    let mut tiny_dst = vec![0u32; 4 * 4];
    let tiny_bg = vec![0xFF_202020u32; 1];
    render_lens_at(&mut tiny_dst, 4, 4, &tiny_bg, 1, 1, 0.0, 0.0, 1.0, false, &LensStyle::capsule());
    assert!(tiny_dst.iter().any(|&p| (p >> 24) > 0));
}
