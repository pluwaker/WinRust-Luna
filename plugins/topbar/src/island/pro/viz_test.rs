//! Tests and offscreen verification snapshot for Island Pro live audio visualizer and droplets.

use super::*;
use winrust_common::luna::audio_fft::NUM_BANDS;

#[test]
fn spectrum_wave_responds_to_live_bands_and_tapers_smoothly() {
    SCALE.set(1.0);
    let quiet = [0.0f32; NUM_BANDS];
    let loud = [0.9f32; NUM_BANDS];
    let p_quiet = viz::wavy_bottom_points_from_spectrum(20.0, 232.0, 38.0, 4.0, 0.5, 2.5, &quiet, 0.0, true);
    let p_loud = viz::wavy_bottom_points_from_spectrum(20.0, 232.0, 38.0, 4.0, 0.5, 2.5, &loud, 0.9, true);
    assert_eq!(p_quiet.len(), p_loud.len());
    assert!(p_loud.iter().all(|&(x, y)| x.is_finite() && y.is_finite()));
    assert!((p_loud[0].1 - 38.0).abs() < 1e-3 && (p_loud.last().unwrap().1 - 38.0).abs() < 1e-3);
    let max_loud = p_loud.iter().map(|&(_, y)| (y - 38.0).abs()).fold(0.0f32, f32::max);
    let max_quiet = p_quiet.iter().map(|&(_, y)| (y - 38.0).abs()).fold(0.0f32, f32::max);
    assert!(max_loud > max_quiet + 2.5, "loud={max_loud} quiet={max_quiet}");
}

#[test]
fn each_wave_lobe_responds_to_its_own_frequency_band() {
    SCALE.set(1.0);
    let mut bass_only = [0.0f32; NUM_BANDS];
    for b in &mut bass_only[0..5] { *b = 0.95; }
    let mut treble_only = [0.0f32; NUM_BANDS];
    for b in &mut treble_only[22..28] { *b = 0.95; }

    let pb = viz::wavy_bottom_points_from_spectrum(0.0, 320.0, 40.0, 6.0, 0.2, 2.5, &bass_only, 0.2, true);
    let pt = viz::wavy_bottom_points_from_spectrum(0.0, 320.0, 40.0, 6.0, 0.2, 2.5, &treble_only, 0.2, true);
    let left_max = |p: &[(f32, f32)]| p[..p.len() / 3].iter().map(|&(_, y)| y).fold(40.0f32, f32::max);
    let right_max = |p: &[(f32, f32)]| p[p.len() * 2 / 3..].iter().map(|&(_, y)| y).fold(40.0f32, f32::max);
    assert!(left_max(&pb) > right_max(&pb) + 2.0, "bass must lift left lobes over right: l={} r={}", left_max(&pb), right_max(&pb));
    assert!(right_max(&pt) > left_max(&pt) + 2.0, "treble must lift right lobes over left: l={} r={}", left_max(&pt), right_max(&pt));
}

#[test]
fn droplets_spawn_only_on_high_intensity_and_decay_cleanly() {
    let mut drops = Vec::new();
    let mut cd = 0.0;
    let mut rng = 42u32;
    let quiet = [0.1f32; NUM_BANDS];
    viz::maybe_spawn_droplets(&mut drops, &quiet, &quiet, 0.2, 0.2, 0.19, &mut cd, &mut rng, 0.016);
    assert!(drops.is_empty(), "low intensity must not spawn droplets");

    let mut loud = [0.2f32; NUM_BANDS];
    for b in &mut loud[0..4] { *b = 0.92; }
    viz::maybe_spawn_droplets(&mut drops, &loud, &quiet, 0.85, 0.90, 0.60, &mut cd, &mut rng, 0.016);
    assert!(!drops.is_empty() && drops.len() <= 18, "high intensity must spawn droplets");
    assert!(drops.iter().all(|d| d.t < 0.35), "bass-only spike must spawn droplets from left bass lobe");
    let y0 = drops[0].y_off;
    viz::step_droplets(&mut drops, 0.05, viz::DROP_ROOM_DIP - 1.5);
    assert!(drops.iter().any(|d| d.y_off > y0), "droplets must move downward");

    for _ in 0..40 {
        viz::step_droplets(&mut drops, 0.05, viz::DROP_ROOM_DIP - 1.5);
    }
    assert!(drops.is_empty(), "droplets must expire and clean up");
}

#[test]
fn render_viz_droplets_snapshot() {
    let _guard = shape_test::cover_test_lock();
    let _gp = shape_test::ensure_gp();
    SCALE.set(1.0);
    let accent = rgb(140, 110, 255);
    let backdrop = 0x0018_1D29u32;
    let mut bands = [0.25f32; NUM_BANDS];
    for (i, b) in bands.iter_mut().enumerate() {
        *b = match i {
            0..=5 => 0.92,
            6..=13 => 0.72,
            14..=21 => 0.48,
            _ => 0.25,
        };
    }
    let drops = vec![
        viz::Droplet { t: 0.28, y_off: 4.5, vx: -0.02, vy: 28.0, radius: 2.3, life: 0.88, max_life: 0.55 },
        viz::Droplet { t: 0.41, y_off: 9.0, vx: -0.01, vy: 36.0, radius: 2.5, life: 0.72, max_life: 0.55 },
        viz::Droplet { t: 0.52, y_off: 6.0, vx: 0.01, vy: 32.0, radius: 2.8, life: 0.95, max_life: 0.55 },
        viz::Droplet { t: 0.63, y_off: 10.5, vx: 0.02, vy: 38.0, radius: 2.2, life: 0.64, max_life: 0.55 },
        viz::Droplet { t: 0.74, y_off: 5.0, vx: 0.02, vy: 26.0, radius: 2.0, life: 0.82, max_life: 0.55 },
    ];
    viz::seed_for_test(bands, 0.86, drops);
    unsafe {
        let png = shape_test::make_sample_cover_png();
        crate::luna::media_pub::seed_cover_bytes_for_test("m6-test-track", png);
        let fonts = island_fonts(1.0);
        let media = snapshot_m6_test::sample_media();
        let cover_wave = luna_view::cover_accent_color(&media.track_key, &media.cover_file).unwrap_or(accent);
        let drop_room = viz::DROP_ROOM_DIP;

        let (pw, ph) = (252i32, (44.0 + drop_room) as i32);
        let pill_wv = shape::WaveSpec { color: cover_wave, amp: 5.6, phase: 0.8, alpha: 245, drop_room, reactive: true };
        let pill_px = shape_test::render_masked_island(pw, ph, 38.0, backdrop, Some(pill_wv), |dc, w, h| {
            let base = monitors::MonitorSnapshot { layout: "EN".into(), ..Default::default() };
            pill::draw_pill(dc, w, h, 0, monitors::PillKind::Music, &base, Some(&media), 0.8, &fonts, accent, true);
        });

        let (dw, dh) = (tabs::DASH_W as i32, (tabs::DASH_H + drop_room) as i32);
        let home_wv = shape::WaveSpec { color: cover_wave, amp: 6.4, phase: 0.8, alpha: 245, drop_room, reactive: true };
        let home_px = shape_test::render_masked_island(dw, dh, 52.0, backdrop, Some(home_wv), |dc, w, h| {
            tabs::draw_tab_bar(dc, w, 0, tabs::Tab::Home, 2, false, &fonts, accent);
            let area = tabs::content_rect(w, h - drop_room as i32, 0);
            tab_home::draw(dc, area, Some(&media), 0.8, 72, false, "Speakers", &fonts, accent, None);
        });

        let (cw, ch) = (dw + 32, ph + dh + 48);
        let mut canvas = vec![0xFF00_0000 | backdrop; (cw * ch) as usize];
        snapshot_m6_test::blit(&mut canvas, cw, ch, &pill_px, pw, ph, (cw - pw) / 2, 16);
        snapshot_m6_test::blit(&mut canvas, cw, ch, &home_px, dw, dh, 16, ph + 32);
        let out = std::path::Path::new(r"d:\WinLoveOnRust\verification-shots\m6\island-viz-droplets.png");
        snapshot_m6_test::save_png(out, cw, ch, &mut canvas);

        let drop_row_start = (ph - 16).max(0) as usize * pw as usize;
        let drop_lit = pill_px[drop_row_start..].iter().filter(|&&p| (p & 0x00FF_FFFF) != backdrop).count();
        assert!(drop_lit > 10, "expected visible droplet pixels below music pill wave, got {drop_lit}");
    }
    viz::clear_for_test();
}
