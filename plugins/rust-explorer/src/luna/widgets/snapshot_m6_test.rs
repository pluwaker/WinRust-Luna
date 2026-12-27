//! Offscreen PNG verification tests for M6: karaoke lyrics, OLED widgets, and magnetic smart guides.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{path::Path, sync::Arc};
use winrust_common::luna::{
    Anchor, WidgetInstance, WidgetKind,
    free_layout,
    lyrics::{self, LyricsData, LyricsSource},
    media::MediaSnapshot,
    store::{DailyPoint, HourlyPoint, NoteItem, TimerState, WeatherCache, WeatherConfig, WeatherFreshness},
    tokens,
};
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};

use super::{
    super::{
        data::{media::LyricsStatus, photo_cache::CachedPhoto, sysmon::SysSnapshot},
        editor::drag_guide,
        scenes::export::save_canvas_to_png,
    },
    render_lyrics, render_media, render_notes, render_sys_timer, render_weather,
    state::HitVisual,
    state_notes::NoteState,
    surface::{Canvas, Palette},
};

fn ensure_gdiplus() -> usize {
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()); }
    token
}

fn synthetic_cover(w: usize, h: usize) -> CachedPhoto {
    let mut bgra = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let glow = (1.0 - ((fx - 0.42).powi(2) + (fy - 0.36).powi(2)).sqrt() * 1.4).max(0.0);
            bgra[i] = (46.0 + 135.0 * (1.0 - fx) + 40.0 * glow).clamp(0.0, 255.0) as u8;     // B
            bgra[i + 1] = (28.0 + 78.0 * (1.0 - fy) + 60.0 * glow).clamp(0.0, 255.0) as u8; // G
            bgra[i + 2] = (140.0 + 115.0 * fx + 35.0 * glow).clamp(0.0, 255.0) as u8;       // R
            bgra[i + 3] = 255;
        }
    }
    CachedPhoto { w: w as u32, h: h as u32, bgra: Arc::new(bgra) }
}

fn has_variance(c: &Canvas) -> bool {
    let len = (c.w * c.h * 4) as usize;
    let px = unsafe { std::slice::from_raw_parts(c.bits.cast::<u8>(), len) };
    let first = [px[0], px[1], px[2], px[3]];
    px.chunks_exact(4).step_by(11).filter(|p| [p[0], p[1], p[2], p[3]] != first).count() > 64
}

#[test]
fn render_m6_verification_pngs() {
    let _gp = ensure_gdiplus();
    let out = Path::new(r"d:\WinLoveOnRust\verification-shots\m6");
    let _ = std::fs::create_dir_all(out);
    let pal = Palette::from_profile("amber");
    let no_vis = |_| HitVisual::default();
    let cover = synthetic_cover(192, 192);
    let inst = |kind: WidgetKind, w: u8, h: u8| {
        let mut i = WidgetInstance::new("m6", kind, Anchor::Left, 0, 0, w, h);
        i.content_id = "m6".into();
        i
    };

    // 1. lyrics-karaoke-m6.png (Enhanced LRC mid-word sweep, 18 DIP bold active line, ambient cover glow).
    let snap = MediaSnapshot {
        generation: 1, track_key: "m6-track".into(), title: "Neon Horizon".into(), artist: "Luna Ensemble".into(),
        app_id: "Spotify.exe".into(), playing: true, pos_ms: 12_150, len_ms: 210_000,
        can_seek: true, can_prev: true, can_next: true, can_play_pause: true, ..Default::default()
    };
    let raw_lrc = "[00:08.00]<00:08.00>Night <00:09.00>lights <00:10.00>fade\n\
                   [00:11.00]<00:11.00>Follow <00:11.60>the <00:11.90>crimson <00:12.50>moonlight<00:13.80>\n\
                   [00:14.00]<00:14.00>Into <00:14.80>the <00:15.40>quiet <00:16.20>sky\n\
                   [00:17.50]<00:17.50>Stars <00:18.40>keep <00:19.00>falling\n";
    let Some(LyricsData::Synced(lines)) = lyrics::parse_lrc_or_txt(raw_lrc) else { panic!("synced") };
    let status = LyricsStatus::Found { data: LyricsData::Synced(lines), from_lrclib: false };
    let lyr = Canvas::new(380, 196, 96).unwrap();
    render_lyrics::render_lyrics_karaoke(&lyr, &pal, &inst(WidgetKind::Lyrics, 2, 1), Some(&snap), 12_150, 210_000, &status, LyricsSource::LocalThenLrclib, 0, 0.0, Some(&cover), false, no_vis);
    assert!(has_variance(&lyr));
    save_canvas_to_png(&lyr, &out.join("lyrics-karaoke-m6.png")).expect("save lyrics-karaoke-m6.png");

    // 2. widgets-oled-m6.png (NowPlaying, Forecast w/ 6 telemetry tiles, CpuMemory, Timer, Notes).
    let np = Canvas::new(344, 344, 96).unwrap();
    render_media::render_now_playing_anim(&np, &pal, &inst(WidgetKind::NowPlaying, 2, 2), Some(&snap), 84_000, Some(&cover), None, 1.0, None, 0.4, no_vis);

    let w_cfg = WeatherConfig { city: "Москва".into(), region: "".into(), country: "RU".into(), lat: 55.75, lon: 37.61 };
    let w_cache = WeatherCache {
        fetched_utc_ms: 1, temp_c: -2.0, code: 2, min_c: -6.0, max_c: 1.0,
        hourly: vec![
            HourlyPoint { hour_label: "12:00".into(), temp_c: -2.0, code: 2 },
            HourlyPoint { hour_label: "13:00".into(), temp_c: -1.0, code: 1 },
            HourlyPoint { hour_label: "14:00".into(), temp_c: 0.0, code: 0 },
            HourlyPoint { hour_label: "15:00".into(), temp_c: 1.0, code: 1 },
            HourlyPoint { hour_label: "16:00".into(), temp_c: -1.0, code: 3 },
            HourlyPoint { hour_label: "17:00".into(), temp_c: -3.0, code: 71 },
        ],
        daily: (0..7).map(|i| DailyPoint { day_label: format!("2026-12-{}", 21 + i), code: 2, min_c: -6.0 + i as f32 * 0.4, max_c: 1.0 }).collect(),
        wind_kmh: 16.0, wind_deg: 235, humidity_pct: 68, dew_point_c: -7.0,
        pressure_hpa: 1018, pressure_rising: 1, sunrise: "08:52".into(), sunset: "16:01".into(),
        precip_today_mm: 2.3, uv_index: 2.4, uv_tomorrow: 3.0,
    };
    let wx = Canvas::new(344, 344, 96).unwrap();
    render_weather::render_forecast_with_tab(&wx, &pal, &inst(WidgetKind::Forecast, 2, 2), Some(&w_cfg), Some(&w_cache), WeatherFreshness::Fresh, 0, no_vis);

    let cpu = Canvas::new(344, 164, 96).unwrap();
    let sys = SysSnapshot {
        cpu_pct: Some(38), mem_pct: Some(62), mem_avail_gib: 6.1, mem_total_gib: 16.0,
        cpu_history: vec![Some(22), Some(28), Some(34), Some(42), Some(36), Some(31), Some(38), Some(45), Some(41), Some(35), Some(38)],
        mem_history: vec![Some(58), Some(59), Some(60), Some(60), Some(61), Some(61), Some(62), Some(62), Some(62), Some(62), Some(62)],
    };
    render_sys_timer::render_cpu_memory_snap(&cpu, &pal, &inst(WidgetKind::CpuMemory, 2, 1), &sys);

    let tmr = Canvas::new(344, 164, 96).unwrap();
    let timer = TimerState { id: "t1".into(), duration_secs: 1500, remaining_ms: 942_000, running: false, deadline_utc_ms: 0, run_id: 0, notified_run_id: 0 };
    render_sys_timer::render_timer_with_frac(&tmr, &pal, &inst(WidgetKind::Timer, 2, 1), &timer, 0.63, false, no_vis);

    let notes = Canvas::new(344, 344, 96).unwrap();
    let ns = NoteState {
        items: vec![
            NoteItem { id: 1, done: true, text: "Обновить погоду Open-Meteo".into() },
            NoteItem { id: 2, done: false, text: "Проверить караоке-текст".into() },
            NoteItem { id: 3, done: false, text: "через 20 минут перерыв".into() },
        ],
        loaded: true, ..Default::default()
    };
    render_notes::render_notes(&notes, &pal, &inst(WidgetKind::Notes, 2, 2), &ns, None, None, None, no_vis);

    let sheet = Canvas::new(1476, 384, 96).unwrap();
    sheet.fill_round_rect(0.0, 0.0, 1476.0, 384.0, 0.0, tokens::argb(0x050608, 255));
    sheet.blit_canvas(&np, 20, 20);
    sheet.blit_canvas(&wx, 384, 20);
    sheet.blit_canvas(&cpu, 748, 20);
    sheet.blit_canvas(&tmr, 748, 200);
    sheet.blit_canvas(&notes, 1112, 20);
    assert!(has_variance(&sheet));
    save_canvas_to_png(&sheet, &out.join("widgets-oled-m6.png")).expect("save widgets-oled-m6.png");

    // 3. smart-guides-m6.png (sibling + snapped preview + luminous alignment guides + 16-DIP gap).
    let sg = Canvas::new(760, 520, 96).unwrap();
    sg.fill_round_rect(0.0, 0.0, 760.0, 520.0, 0.0, tokens::argb(0x090B10, 255));
    let sib = [[120, 48, 220, 164], [400, 228, 220, 164]];
    for &[x, y, w, h] in &sib {
        sg.fill_round_rect(x as f32, y as f32, w as f32, h as f32, 20.0, tokens::argb(0x161922, 240));
        sg.stroke_round_rect(x as f32, y as f32, w as f32, h as f32, 20.0, 1.5, tokens::argb(0xFFFFFF, 46));
    }
    let res = free_layout::snap_widget(125, 232, 220, 164, 760, 520, &sib, true);
    assert_eq!((res.x_dip, res.y_dip), (120, 228));
    assert!(!res.guides.is_empty());
    unsafe { sg.with_graphics(|g| drag_guide::draw_snap_guides(g, &res.guides, 96)); }
    sg.fill_round_rect(res.x_dip as f32, res.y_dip as f32, 220.0, 164.0, 20.0, tokens::argb(0x64D2FF, 38));
    sg.stroke_round_rect(res.x_dip as f32, res.y_dip as f32, 220.0, 164.0, 20.0, 2.0, tokens::argb(0x64D2FF, 235));
    assert!(has_variance(&sg));
    save_canvas_to_png(&sg, &out.join("smart-guides-m6.png")).expect("save smart-guides-m6.png");
}
