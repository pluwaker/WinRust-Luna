//! Offscreen render verification snapshot test (`#[ignore]`): saves M4.2 target-comparison `Canvas` PNGs via WIC.
#![allow(unsafe_op_in_unsafe_fn)]
use std::path::Path;
use winrust_common::luna::{
    Anchor, WidgetInstance, WidgetKind,
    lyrics::{LyricLine, LyricsData, LyricsSource},
    media::MediaSnapshot,
    store::{DailyPoint, HourlyPoint, NoteItem, TimerState, WeatherCache, WeatherConfig, WeatherFreshness},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
};
use super::{
    super::data::{media::LyricsStatus, sysmon::SysSnapshot},
    render_a, render_b, render_lyrics, render_media, render_notes, render_weather,
    state::{CalendarState, HitVisual},
    state_notes::NoteState,
    surface::{Canvas, Palette},
};

pub(super) fn save_canvas_to_png(c: &Canvas, path: &Path) -> Result<(), String> {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    save_canvas_png(c, path);
    Ok(())
}

fn save_canvas_png(c: &Canvas, path: &Path) {
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let (w, h) = (c.w as u32, c.h as u32);
    let stride = w * 4;
    let len = (stride * h) as usize;
    let mut bgra = vec![0u8; len];
    unsafe {
        let src = std::slice::from_raw_parts(c.bits.cast::<u8>(), len);
        for i in (0..len).step_by(4) {
            let a = src[i + 3] as u32;
            let (dr, dg, db) = (10u32, 11u32, 15u32);
            bgra[i] = ((src[i] as u32 + (db * (255 - a) + 127) / 255).min(255)) as u8;
            bgra[i + 1] = ((src[i + 1] as u32 + (dg * (255 - a) + 127) / 255).min(255)) as u8;
            bgra[i + 2] = ((src[i + 2] as u32 + (dr * (255 - a) + 127) / 255).min(255)) as u8;
            bgra[i + 3] = 255;
        }
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC factory");
        let stream = factory.CreateStream().expect("WIC stream");
        stream.InitializeFromFilename(&HSTRING::from(path.to_string_lossy().as_ref()), GENERIC_WRITE.0).expect("init stream");
        let enc = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).expect("PNG encoder");
        enc.Initialize(&stream, WICBitmapEncoderNoCache).expect("init encoder");
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).expect("new frame");
        let frame = frame.expect("frame");
        frame.Initialize(None).expect("init frame");
        frame.SetSize(w, h).expect("set size");
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt).expect("set format");
        frame.WritePixels(h, stride, &bgra).expect("write pixels");
        frame.Commit().expect("commit frame");
        enc.Commit().expect("commit encoder");
    }
}

fn ensure_gdiplus() -> usize {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()); }
    token
}

#[test]
#[ignore]
fn render_verification_pngs() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _gp = ensure_gdiplus();
    let out = Path::new(r"d:\WinLoveOnRust\verification-shots");
    let pal = Palette::from_profile("amber");
    let inst = |kind: WidgetKind, w: u8, h: u8| {
        let mut i = WidgetInstance::new("snap", kind, Anchor::Left, 0, 0, w, h);
        i.content_id = "c1".into();
        i
    };
    let no_vis = |_| HitVisual::default();

    // 1. notes-m42.png (344 x 344)
    let c = Canvas::new(344, 344, 96).unwrap();
    let ns = NoteState {
        items: vec![
            NoteItem { id: 1, done: false, text: "Собрать проект".into() },
            NoteItem { id: 2, done: false, text: "Проверить тайминги".into() },
        ],
        loaded: true, ..Default::default()
    };
    render_notes::render_notes(&c, &pal, &inst(WidgetKind::Notes, 2, 2), &ns, None, None, None, no_vis);
    save_canvas_png(&c, &out.join("notes-m42.png"));

    // 2. cpu-timer-m42.png (164 x 164 CPU S + 164 x 164 Timer S)
    let cpu_c = Canvas::new(164, 164, 96).unwrap();
    let sys = SysSnapshot {
        cpu_pct: Some(23), mem_pct: Some(30), mem_avail_gib: 11.2, mem_total_gib: 16.0,
        cpu_history: vec![
            Some(18), Some(20), Some(22), Some(27), Some(24), Some(21), Some(23), Some(26),
            Some(25), Some(22), Some(20), Some(24), Some(28), Some(25), Some(21), Some(23),
            Some(20), Some(22), Some(25), Some(24), Some(21), Some(19), Some(22), Some(23),
        ],
        mem_history: vec![Some(30); 24],
    };
    render_a::render_cpu_memory_snap(&cpu_c, &pal, &inst(WidgetKind::CpuMemory, 1, 1), &sys);
    let tmr_c = Canvas::new(164, 164, 96).unwrap();
    let timer = TimerState { id: "t1".into(), duration_secs: 1500, remaining_ms: 1_500_000, running: false, deadline_utc_ms: 0, run_id: 0, notified_run_id: 0 };
    render_a::render_timer(&tmr_c, &pal, &inst(WidgetKind::Timer, 1, 1), &timer, false, no_vis);
    let comp = Canvas::new(360, 188, 96).unwrap();
    comp.blit_canvas(&cpu_c, 12, 12);
    comp.blit_canvas(&tmr_c, 184, 12);
    save_canvas_png(&comp, &out.join("cpu-timer-m42.png"));

    // 3. lyrics-m42.png (344 x 164)
    let snap = MediaSnapshot {
        generation: 1, track_key: "k1".into(), title: "at4chm3nt".into(), artist: "".into(),
        app_id: "ru.yandex.desktop.music".into(), playing: true, pos_ms: 82_000, len_ms: 215_000,
        can_seek: true, can_prev: true, can_next: true, can_play_pause: true, ..Default::default()
    };
    let synced = LyricsStatus::Found {
        data: LyricsData::Synced(vec![
            LyricLine { at_ms: 70_000, text: "Первый куплет звучит".into() },
            LyricLine { at_ms: 80_000, text: "Я убитый вновь, и я под твоим окном".into() },
            LyricLine { at_ms: 92_000, text: "Я устал и противишь, и этим меня убьёшь".into() },
            LyricLine { at_ms: 104_000, text: "И всё равно в себя приду, я сильнее".into() },
        ]),
        from_lrclib: false,
    };
    let lyr_c = Canvas::new(344, 164, 96).unwrap();
    render_lyrics::render_lyrics(&lyr_c, &pal, &inst(WidgetKind::Lyrics, 2, 1), Some(&snap), 82_000, &synced, LyricsSource::LocalThenLrclib, 0, None, false, no_vis);
    save_canvas_png(&lyr_c, &out.join("lyrics-m42.png"));

    // 4. calendar-weather-m42.png (344 x 344 Calendar + 344 x 344 Weather)
    let cal_c = Canvas::new(344, 344, 96).unwrap();
    let cal = CalendarState { viewed: (2026, 12), last_today: (2026, 12, 27), monday_first: true };
    render_b::render_month(&cal_c, &pal, &inst(WidgetKind::Month, 2, 2), &cal, false, no_vis);
    let w_cfg = WeatherConfig { city: "Рязань".into(), region: "".into(), country: "Россия".into(), lat: 54.63, lon: 39.74 };
    let w_cache = WeatherCache {
        fetched_utc_ms: 1, temp_c: -3.0, code: 3, min_c: -4.0, max_c: -2.0,
        hourly: vec![
            HourlyPoint { hour_label: "19:00".into(), temp_c: -3.0, code: 3 },
            HourlyPoint { hour_label: "20:00".into(), temp_c: -3.0, code: 3 },
            HourlyPoint { hour_label: "21:00".into(), temp_c: -3.0, code: 3 },
            HourlyPoint { hour_label: "22:00".into(), temp_c: -2.0, code: 3 },
            HourlyPoint { hour_label: "23:00".into(), temp_c: -2.0, code: 2 },
            HourlyPoint { hour_label: "00:00".into(), temp_c: -3.0, code: 3 },
        ],
        daily: vec![
            DailyPoint { day_label: "2026-12-27".into(), code: 3, min_c: -4.0, max_c: -2.0 },
            DailyPoint { day_label: "2026-12-28".into(), code: 3, min_c: -3.0, max_c: -2.0 },
            DailyPoint { day_label: "2026-12-29".into(), code: 71, min_c: -3.0, max_c: 1.0 },
            DailyPoint { day_label: "2026-12-30".into(), code: 2, min_c: -2.0, max_c: 0.0 },
            DailyPoint { day_label: "2026-12-31".into(), code: 0, min_c: -1.0, max_c: 0.0 },
        ],
        ..Default::default()
    };
    let wx_c = Canvas::new(344, 344, 96).unwrap();
    render_weather::render_forecast_with(&wx_c, &pal, &inst(WidgetKind::Forecast, 2, 2), Some(&w_cfg), Some(&w_cache), WeatherFreshness::Fresh, no_vis);
    let cw = Canvas::new(728, 368, 96).unwrap();
    cw.blit_canvas(&cal_c, 12, 12);
    cw.blit_canvas(&wx_c, 372, 12);
    save_canvas_png(&cw, &out.join("calendar-weather-m42.png"));

    // 5. now-playing-m42.png (344 x 164)
    let np_c = Canvas::new(344, 164, 96).unwrap();
    render_media::render_now_playing(&np_c, &pal, &inst(WidgetKind::NowPlaying, 2, 1), Some(&snap), 82_000, None, None, |i| {
        if i == 1 { HitVisual { hover_t: 1.0, pressed: false, focused: false } } else { HitVisual::default() }
    });
    save_canvas_png(&np_c, &out.join("now-playing-m42.png"));

    // 6. photo-empty.png (320 x 220)
    let ph_c = Canvas::new(320, 220, 96).unwrap();
    render_a::render_photo(&ph_c, &pal, &inst(WidgetKind::Photo, 2, 2), |_| HitVisual { hover_t: 0.6, pressed: false, focused: false });
    save_canvas_png(&ph_c, &out.join("photo-empty.png"));
}
