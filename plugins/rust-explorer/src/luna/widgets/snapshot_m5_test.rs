//! Offscreen rendering tests for M5 widgets (`Cover`, `Spectrum`, `Custom`, `Event`, `Devices`).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{path::Path, sync::Arc};
use winrust_common::luna::{
    Anchor, WidgetInstance, WidgetKind,
    audio_fft::{AudioStatus, NUM_BANDS, SpectrumFrame},
    builder,
    media::MediaSnapshot,
};
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};

use super::{
    super::data::{photo_cache::CachedPhoto, sysmon::SysSnapshot},
    render_m5,
    snapshot_test::save_canvas_to_png,
    surface::{Canvas, Palette},
};

fn ensure_gdiplus() -> usize {
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()); }
    token
}

fn active_spectrum() -> SpectrumFrame {
    let mut bands = [0.0f32; NUM_BANDS];
    for (i, b) in bands.iter_mut().enumerate() {
        let t = i as f32 / NUM_BANDS as f32;
        *b = (0.28 + 0.58 * (t * std::f32::consts::PI).sin() + 0.14 * (t * 14.0).cos().abs()).clamp(0.0, 1.0);
    }
    SpectrumFrame { bands, rms: 0.62, peak: 0.91, is_silent: false, status: AudioStatus::Running }
}

fn has_non_blank_variance(c: &Canvas) -> bool {
    let len = (c.w * c.h * 4) as usize;
    let px = unsafe { std::slice::from_raw_parts(c.bits.cast::<u8>(), len) };
    let first = [px[0], px[1], px[2], px[3]];
    let mut diff_count = 0usize;
    let mut bright_count = 0usize;
    for chunk in px.chunks_exact(4).step_by(7) {
        if [chunk[0], chunk[1], chunk[2], chunk[3]] != first { diff_count += 1; }
        let lum = chunk[0].max(chunk[1]).max(chunk[2]);
        if lum >= 70 { bright_count += 1; }
    }
    diff_count > 64 && bright_count > 16
}

#[test]
fn render_m5_widgets_and_save_pulse_png() {
    let _gp = ensure_gdiplus();
    let pal = Palette::from_profile("pulse");
    let out_dir = Path::new(r"d:\WinLoveOnRust\verification-shots\m5");
    let frame = active_spectrum();
    let inst = |id: &str, kind: WidgetKind, w: u8, h: u8, cid: &str, title: &str| {
        let mut i = WidgetInstance::new(id, kind, Anchor::Left, 0, 0, w, h);
        i.content_id = cid.into();
        i.title = title.into();
        i
    };

    // Synthetic gradient album cover (192x192 PBGRA).
    let (cw, ch) = (192usize, 192usize);
    let mut art = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        for x in 0..cw {
            let i = (y * cw + x) * 4;
            let fx = x as f32 / cw as f32;
            let fy = y as f32 / ch as f32;
            let ring = (((fx - 0.5).powi(2) + (fy - 0.45).powi(2)).sqrt() * 14.0).sin().abs();
            art[i] = (48.0 + 185.0 * (1.0 - fy) + 22.0 * ring).clamp(0.0, 255.0) as u8;
            art[i + 1] = (42.0 + 95.0 * fx + 35.0 * ring).clamp(0.0, 255.0) as u8;
            art[i + 2] = (120.0 + 130.0 * fy + 10.0 * ring).clamp(0.0, 255.0) as u8;
            art[i + 3] = 255;
        }
    }
    let cover_pic = CachedPhoto { w: cw as u32, h: ch as u32, bgra: Arc::new(art) };
    let snap = MediaSnapshot {
        generation: 1, track_key: "pulse-demo".into(), title: "Midnight Signal".into(), artist: "Luna Ensemble".into(),
        app_id: "Spotify.exe".into(), playing: true, pos_ms: 64_000, len_ms: 210_000,
        can_seek: true, can_prev: true, can_next: true, can_play_pause: true, ..Default::default()
    };

    let cover_c = Canvas::new(192, 192, 96).unwrap();
    render_m5::render_cover(&cover_c, &pal, &inst("cov", WidgetKind::Cover, 2, 2, "", ""), Some(&snap), Some(&cover_pic));
    assert!(has_non_blank_variance(&cover_c), "Cover widget rendered blank");

    let spec_c = Canvas::new(344, 164, 96).unwrap();
    render_m5::render_spectrum_frame(&spec_c, &pal, &inst("spec", WidgetKind::Spectrum, 2, 1, "", ""), &frame);
    assert!(has_non_blank_variance(&spec_c), "Spectrum widget rendered blank");

    let custom_c = Canvas::new(344, 164, 96).unwrap();
    let tpl = builder::default_dot_clock_template();
    let sys = SysSnapshot { cpu_pct: Some(34), mem_pct: Some(58), ..Default::default() };
    render_m5::render_custom_template(&custom_c, &pal, &inst("cust", WidgetKind::Custom, 2, 1, "dot-clock", "Dot Clock"), &tpl, Some(&snap), &sys, "12:30", Some(-2.0));
    assert!(has_non_blank_variance(&custom_c), "Custom dot-clock widget rendered blank");

    let evt_c = Canvas::new(164, 164, 96).unwrap();
    render_m5::render_event(&evt_c, &pal, &inst("evt", WidgetKind::Event, 1, 1, "2027-01-01", "New Year"));
    assert!(has_non_blank_variance(&evt_c), "Event widget rendered blank");

    let dev_c = Canvas::new(164, 164, 96).unwrap();
    render_m5::render_devices(&dev_c, &pal, &inst("dev", WidgetKind::Devices, 1, 1, "", ""));
    assert!(has_non_blank_variance(&dev_c), "Devices widget rendered blank");

    let sheet = Canvas::new(760, 412, 96).unwrap();
    sheet.blit_canvas(&cover_c, 20, 20);
    sheet.blit_canvas(&evt_c, 20, 228);
    sheet.blit_canvas(&spec_c, 232, 20);
    sheet.blit_canvas(&custom_c, 232, 204);
    sheet.blit_canvas(&dev_c, 592, 20);
    save_canvas_to_png(&sheet, &out_dir.join("pulse-widgets-m5.png")).expect("save pulse png");
}
