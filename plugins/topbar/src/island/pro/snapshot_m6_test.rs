//! Unit tests and offscreen PNG verification snapshots for Island Pro M6.
use super::*;
use std::path::Path;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDisposeImage, GdipSaveImageToFile, GdiplusStartup,
    GdiplusStartupInput, GpBitmap, GpImage,
};
use windows_sys::core::GUID;
use winrust_common::luna::{
    island_state::{ReminderItem, TimerHudSnapshot},
    store::{DailyPoint, HourlyPoint, WeatherCache, WeatherConfig},
};

const PNG_CLSID: GUID = GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
const PIXEL_FMT_32BPP_PARGB: i32 = 0x000E_200B;

fn ensure_gp() -> usize {
    let mut tok = 0usize;
    let inp = GdiplusStartupInput { GdiplusVersion: 1, ..unsafe { zeroed() } };
    unsafe { GdiplusStartup(&mut tok, &inp, null_mut()); }
    tok
}

unsafe fn with_surface(w: i32, h: i32, draw: impl FnOnce(HDC, i32, i32)) -> Vec<u32> {
    let scr = GetDC(null_mut());
    let dc = CreateCompatibleDC(scr);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..zeroed()
    };
    let mut bits: *mut std::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    assert!(!bmp.is_null() && !bits.is_null());
    let old = SelectObject(dc, bmp);
    let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
    px.fill(0x000E_1015);
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::dwrite::begin_text_frame(dc, w, h);
    draw(dc, w, h);
    winrust_common::dwrite::finish_text_frame();
    GdiFlush();
    let out = px.iter().map(|&p| 0xFF00_0000 | (p & 0x00FF_FFFF)).collect();
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), scr);
    out
}

pub(super) unsafe fn save_png(path: &Path, w: i32, h: i32, bgra: &mut [u32]) {
    if let Some(p) = path.parent() { let _ = std::fs::create_dir_all(p); }
    let mut img: *mut GpBitmap = null_mut();
    assert_eq!(GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FMT_32BPP_PARGB, bgra.as_mut_ptr().cast(), &mut img), 0);
    let wpath = wide(&path.to_string_lossy());
    assert_eq!(GdipSaveImageToFile(img as *mut GpImage, wpath.as_ptr(), &PNG_CLSID, null()), 0);
    GdipDisposeImage(img as *mut GpImage);
}

fn sample_weather() -> (WeatherConfig, WeatherCache) {
    let cfg = WeatherConfig { city: "Москва".into(), region: "".into(), country: "RU".into(), lat: 55.75, lon: 37.61 };
    let cache = WeatherCache {
        fetched_utc_ms: 1000,
        temp_c: 14.0,
        code: 2,
        min_c: 9.0,
        max_c: 18.0,
        hourly: (0..7).map(|i| HourlyPoint { hour_label: format!("{:02}:00", 12 + i), temp_c: 14.0 + i as f32 * 0.5, code: (i % 4) as u16 }).collect(),
        daily: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].iter().enumerate().map(|(i, d)| DailyPoint { day_label: (*d).into(), code: (i % 3) as u16, min_c: 8.0 + i as f32, max_c: 16.0 + i as f32 }).collect(),
        wind_kmh: 14.0,
        wind_deg: 230,
        humidity_pct: 62,
        dew_point_c: 6.5,
        pressure_hpa: 1016,
        pressure_rising: 1,
        sunrise: "06:12".into(),
        sunset: "19:44".into(),
        precip_today_mm: 2.4,
        uv_index: 4.5,
        uv_tomorrow: 5.0,
    };
    (cfg, cache)
}

pub(super) fn sample_media() -> crate::quick::Media {
    crate::quick::Media {
        title: "Midnight City".into(),
        artist: "M83".into(),
        playing: true,
        pos: 92_000,
        len: 244_000,
        at: crate::quick::wall_ms(),
        track_key: "m6-test-track".into(),
        ..Default::default()
    }
}

#[test]
fn pro_tabs_have_exactly_seven_and_no_ai_chat() {
    assert_eq!(tabs::Tab::ALL.len(), 7);
    for t in tabs::Tab::ALL {
        let lbl = t.label(3).to_lowercase();
        assert!(!lbl.contains("chat") && !lbl.contains("чат") && !lbl.contains("ai"));
    }
}

#[test]
fn wave_tapers_to_zero_and_springs_settle() {
    let pts = wave::wave_points(10.0, 210.0, 38.0, 3.5, 0.7, 4.0);
    assert!(pts.len() >= 10);
    assert!((pts[0].1 - 38.0).abs() < 1e-3);
    assert!((pts.last().unwrap().1 - 38.0).abs() < 1e-3);
    assert!(pts.iter().any(|&(_, y)| (y - 38.0).abs() > 0.5));

    let mut sp = wave::PillSprings::new(36.0, 4.0);
    for _ in 0..90 {
        let _ = sp.step(640.0, 310.0, 1.0 / 60.0, true);
    }
    assert!(sp.w.is_settled(0.5) && sp.h.is_settled(0.5));
}

#[test]
fn steam_acf_parser_and_pill_priority() {
    let acf = "\"AppState\"\n{\n\"name\" \"Cyberpunk 2077\"\n\"StateFlags\" \"1026\"\n\"BytesDownloaded\" \"500\"\n\"BytesToDownload\" \"1000\"\n}";
    assert_eq!(monitors::parse_steam_acf(acf), Some(("Cyberpunk 2077".into(), 500, 1000)));
    let done = "\"AppState\"\n{\n\"name\" \"Portal\"\n\"StateFlags\" \"4\"\n\"BytesDownloaded\" \"100\"\n\"BytesToDownload\" \"100\"\n}";
    assert_eq!(monitors::parse_steam_acf(done), None);

    let mut s = monitors::MonitorSnapshot::default();
    assert_eq!(monitors::pick_pill(&s, 100, false, true), monitors::PillKind::Idle);
    assert_eq!(monitors::pick_pill(&s, 100, false, false), monitors::PillKind::Hidden);
    s.caps_on = true;
    assert_eq!(monitors::pick_pill(&s, 100, false, true), monitors::PillKind::Caps);
    s.mic_in_use = true;
    assert_eq!(monitors::pick_pill(&s, 100, false, true), monitors::PillKind::Privacy);
    assert_eq!(monitors::pick_pill(&s, 100, true, true), monitors::PillKind::Music);
    s.download = Some(monitors::DownloadInfo { name: "x".into(), pct: 40, mb_s: 12.0, steam: true });
    assert_eq!(monitors::pick_pill(&s, 100, true, true), monitors::PillKind::Download);
    s.copied_until = 500;
    assert_eq!(monitors::pick_pill(&s, 100, true, true), monitors::PillKind::Copied);
}

#[test]
fn all_twelve_text_tools_work_and_reminder_buttons_fit() {
    assert_eq!(tab_text_note::apply_text_tool(0, "ghbdtn").0, "привет");
    assert_eq!(tab_text_note::apply_text_tool(1, "hi").0, "HI");
    assert_eq!(tab_text_note::apply_text_tool(2, "HI").0, "hi");
    assert_eq!(tab_text_note::apply_text_tool(3, "hello world").0, "Hello World");
    assert_eq!(tab_text_note::apply_text_tool(4, "hELLO. wORLD").0, "Hello. World");
    assert_eq!(tab_text_note::apply_text_tool(5, "Привет").0, "Privet");
    assert_eq!(tab_text_note::apply_text_tool(6, "a\nb").0, "a b");
    assert_eq!(tab_text_note::apply_text_tool(7, "a   b").0, "a b");
    assert!(tab_text_note::apply_text_tool(8, "{\"a\":1}").1);
    assert!(tab_text_note::apply_text_tool(9, "{ \"a\": 1 }").1);
    let b64 = tab_text_note::apply_text_tool(10, "Luna").0;
    assert_eq!(tab_text_note::apply_text_tool(11, &b64).0, "Luna");

    let btns = pill::pill_buttons(monitors::PillKind::Reminder, 298, 44, 0);
    assert_eq!(btns.len(), 2);
    assert!(btns[0].0.right <= btns[1].0.left && btns[1].0.right <= 298);
}

pub(super) fn blit(dst: &mut [u32], dw: i32, dh: i32, src: &[u32], sw: i32, sh: i32, ox: i32, oy: i32) {
    for y in 0..sh {
        let dy = oy + y;
        if dy < 0 || dy >= dh { continue; }
        for x in 0..sw {
            let dx = ox + x;
            if dx < 0 || dx >= dw { continue; }
            dst[(dy * dw + dx) as usize] = src[(y * sw + x) as usize];
        }
    }
}

#[test]
fn render_m6_verification_snapshots() {
    let _gp = ensure_gp();
    SCALE.set(1.0);
    let accent = rgb(140, 110, 255);
    let dir = Path::new(r"d:\WinLoveOnRust\verification-shots\m6");
    let (wcfg, wcache) = sample_weather();
    let media = sample_media();

    unsafe {
        let _guard = shape_test::cover_test_lock();
        let png = shape_test::make_sample_cover_png();
        crate::luna::media_pub::seed_cover_bytes_for_test("m6-test-track", png);
        let fonts = island_fonts(1.0);
        let backdrop = 0x0018_1D29u32;

        // 1. Collapsed pill states composite with real wavy silhouette cutout & album cover
        let (cw, ch) = (360i32, 384i32);
        let mut pills_px = vec![0xFF00_0000 | backdrop; (cw * ch) as usize];
        let mut base = monitors::MonitorSnapshot {
            weather: Some(wcache.clone()),
            weather_cfg: Some(wcfg.clone()),
            layout: "EN".into(),
            cpu_pct: 18,
            download: Some(monitors::DownloadInfo { name: "Cyberpunk 2077".into(), pct: 64, mb_s: 48.2, steam: true }),
            timer: Some(TimerHudSnapshot { label: "Focus".into(), remain_secs: 14 * 60 + 20, total_secs: 25 * 60, running: true, updated_utc_ms: 1 }),
            reminder: Some(ReminderItem { id: "r1".into(), text: "Выключить плиту".into(), due_utc_ms: 1, repeat_daily: false, done: false }),
            copied_until: 999999,
            ..Default::default()
        };
        let cover_wave = luna_view::cover_accent_color(&media.track_key, &media.cover_file).unwrap_or(accent);
        let cases: [(monitors::PillKind, Option<shape::WaveSpec>); 6] = [
            (monitors::PillKind::Idle, None),
            (monitors::PillKind::Music, Some(shape::WaveSpec { color: accent, amp: 4.0, phase: 0.7, alpha: 240, drop_room: viz::DROP_ROOM_DIP, reactive: true })),
            (monitors::PillKind::Download, None),
            (monitors::PillKind::Timer, Some(shape::WaveSpec { color: wave::WAVE_AMBER, amp: 2.2, phase: 0.5, alpha: 210, drop_room: 0.0, reactive: false })),
            (monitors::PillKind::Reminder, Some(shape::WaveSpec { color: wave::WAVE_AMBER, amp: 3.0, phase: 0.9, alpha: 230, drop_room: 0.0, reactive: false })),
            (monitors::PillKind::Copied, None),
        ];
        let mut y = 16;
        for (kind, wave_opt) in cases {
            let (pw, ph) = pill::pill_dims(kind, &base);
            let (pwi, phi) = (pw as i32, ph as i32);
            let sub = shape_test::render_masked_island(pwi, phi, phi as f32, backdrop, wave_opt, |dc, w, h| {
                pill::draw_pill(dc, w, h, 0, kind, &base, Some(&media), 0.7, &fonts, accent, wave_opt.is_some());
            });
            blit(&mut pills_px, cw, ch, &sub, pwi, phi, (cw - pwi) / 2, y);
            y += phi + 18;
        }
        base.lyric_line = None;
        save_png(&dir.join("island-pills-m6.png"), cw, ch, &mut pills_px);

        // 2. Expanded Tab 1 Home with wavy bottom silhouette (cover color) & album cover art
        let (dw, dh) = (tabs::DASH_W as i32, (tabs::DASH_H + viz::DROP_ROOM_DIP) as i32);
        let mut home_px = shape_test::render_masked_island(
            dw,
            dh,
            52.0,
            backdrop,
            Some(shape::WaveSpec { color: cover_wave, amp: 5.0, phase: 0.8, alpha: 240, drop_room: viz::DROP_ROOM_DIP, reactive: true }),
            |dc, w, h| {
                tabs::draw_tab_bar(dc, w, 0, tabs::Tab::Home, 2, false, &fonts, accent);
                let area = tabs::content_rect(w, h - viz::DROP_ROOM_DIP as i32, 0);
                tab_home::draw(dc, area, Some(&media), 0.8, 72, false, "Speakers", &fonts, accent, None);
            },
        );
        save_png(&dir.join("island-home-m6.png"), dw, dh, &mut home_px);

        // 3. Expanded Tab 6 Weather + Tab 7 Controls stacked (separate DirectWrite frames!)
        let dh = tabs::DASH_H as i32;
        let tot_h = dh * 2 + 16;
        let mut wc_px = vec![0xFF0E_1015u32; (dw * tot_h) as usize];
        let weather_px = with_surface(dw, dh, |dc, w, h| {
            let s1 = RECT { left: 0, top: 0, right: w, bottom: h };
            round_fill(dc, s1, wave::OLED_BG, 34.0);
            wave::draw_rounded_stroke(dc, s1, wave::CARD_LINE, 1.0, 34.0, 220);
            tabs::draw_tab_bar(dc, w, 0, tabs::Tab::Weather, 2, false, &fonts, accent);
            tab_weather_ctrl::draw_weather(dc, tabs::content_rect(w, h, 0), Some(&wcfg), Some(&wcache), true, &fonts, accent);
        });
        let ctrl_px = with_surface(dw, dh, |dc, w, h| {
            let s2 = RECT { left: 0, top: 0, right: w, bottom: h };
            round_fill(dc, s2, wave::OLED_BG, 34.0);
            wave::draw_rounded_stroke(dc, s2, wave::CARD_LINE, 1.0, 34.0, 220);
            tabs::draw_tab_bar(dc, w, 0, tabs::Tab::Controls, 2, true, &fonts, accent);
            let snap = monitors::MonitorSnapshot { cpu_pct: 24, ram_pct: 58, gpu_pct: 12, down_bps: 4_500_000, up_bps: 820_000, ..Default::default() };
            tab_weather_ctrl::draw_controls(dc, tabs::content_rect(w, h, 0), true, true, true, 78, &snap, &fonts, accent);
        });
        blit(&mut wc_px, dw, tot_h, &weather_px, dw, dh, 0, 0);
        blit(&mut wc_px, dw, tot_h, &ctrl_px, dw, dh, 0, dh + 16);
        save_png(&dir.join("island-weather-controls-m6.png"), dw, tot_h, &mut wc_px);
    }
}
