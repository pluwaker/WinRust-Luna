//! Offscreen render verification snapshot test (`#[ignore]`): saves real `Canvas` PNGs via WIC.
#![allow(unsafe_op_in_unsafe_fn)]
use std::path::Path;
use winrust_common::luna::{
    Anchor, WidgetInstance, WidgetKind,
    lyrics::{LyricLine, LyricsData, LyricsSource},
    media::MediaSnapshot,
    store::{NoteItem, TimerState},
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
    super::data::media::LyricsStatus,
    host_notes::NoteEditTarget,
    render_a, render_b, render_lyrics, render_media, render_notes,
    state::{CalendarState, HitAction, HitVisual},
    state_notes::NoteState,
    surface::{Canvas, Palette},
};

fn save_canvas_png(c: &Canvas, path: &Path) {
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let w = c.w as u32;
    let h = c.h as u32;
    let stride = w * 4;
    let len = (stride * h) as usize;
    let mut bgra = vec![0u8; len];
    unsafe {
        let src = std::slice::from_raw_parts(c.bits.cast::<u8>(), len);
        // Un-premultiply PARGB -> straight BGRA over dark desktop backdrop so PNGs preview accurately.
        for i in (0..len).step_by(4) {
            let a = src[i + 3] as u32;
            let (dr, dg, db) = (20u32, 22u32, 30u32);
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
    let dummy_inst = |kind: WidgetKind, w: u8, h: u8| {
        let mut i = WidgetInstance::new("snap", kind, Anchor::Left, 0, 0, w, h);
        i.content_id = "c1".into();
        i
    };
    let no_vis = |_| HitVisual::default();

    // 1. notes-active.png
    let c = Canvas::new(340, 260, 96).unwrap();
    let ns = NoteState {
        items: vec![
            NoteItem { id: 1, done: false, text: "Проверить фокус ввода".into() },
            NoteItem { id: 2, done: true, text: "Исправить слои заметок".into() },
            NoteItem { id: 3, done: false, text: "Подключить LRCLIB".into() },
        ],
        loaded: true,
        ..Default::default()
    };
    render_notes::render_notes(&c, &pal, &dummy_inst(WidgetKind::Notes, 2, 2), &ns, None, Some(NoteEditTarget::QuickAdd), Some(&HitAction::NoteToggle(1)), |i| {
        if i == 0 { HitVisual { hover_t: 1.0, pressed: false, focused: true } } else { HitVisual::default() }
    });
    save_canvas_png(&c, &out.join("notes-active.png"));

    // 2. photo-empty.png
    let c = Canvas::new(320, 220, 96).unwrap();
    render_a::render_photo(&c, &pal, &dummy_inst(WidgetKind::Photo, 2, 2), |_| HitVisual { hover_t: 0.6, pressed: false, focused: false });
    save_canvas_png(&c, &out.join("photo-empty.png"));

    // 3. lyrics-notfound.png
    let c = Canvas::new(340, 240, 96).unwrap();
    render_lyrics::render_lyrics(&c, &pal, &dummy_inst(WidgetKind::Lyrics, 2, 2), None, 0, &LyricsStatus::NotFound, LyricsSource::LocalThenLrclib, 0, no_vis);
    save_canvas_png(&c, &out.join("lyrics-notfound.png"));

    // 4. lyrics-before-first.png & lyrics-synced.png (timing-test.lrc)
    let synced = LyricsStatus::Found {
        data: LyricsData::Synced(vec![
            LyricLine { at_ms: 1_000, text: "Метка 1".into() },
            LyricLine { at_ms: 10_000, text: "Метка 2".into() },
            LyricLine { at_ms: 41_000, text: "Метка 3".into() },
            LyricLine { at_ms: 43_000, text: "Метка 4".into() },
            LyricLine { at_ms: 60_000, text: "Метка 5".into() },
        ]),
        from_lrclib: false,
    };
    let c = Canvas::new(340, 240, 96).unwrap();
    render_lyrics::render_lyrics(&c, &pal, &dummy_inst(WidgetKind::Lyrics, 2, 2), None, 500, &synced, LyricsSource::LocalOnly, 0, no_vis);
    save_canvas_png(&c, &out.join("lyrics-before-first.png"));
    let c = Canvas::new(340, 240, 96).unwrap();
    render_lyrics::render_lyrics(&c, &pal, &dummy_inst(WidgetKind::Lyrics, 2, 2), None, 41_500, &synced, LyricsSource::LocalOnly, 0, no_vis);
    save_canvas_png(&c, &out.join("lyrics-synced.png"));

    // 5. now-playing.png & now-playing-noseek.png
    let c = Canvas::new(340, 170, 96).unwrap();
    let snap = MediaSnapshot {
        generation: 1, track_key: "k1".into(), title: "Midnight Drive".into(), artist: "Aurora Synth".into(),
        app_id: "YandexMusic".into(), playing: true, pos_ms: 82_000, len_ms: 215_000,
        can_seek: true, can_prev: true, can_next: true, can_play_pause: true,
        output_name: "Headphones".into(), ..MediaSnapshot::default()
    };
    render_media::render_now_playing(&c, &pal, &dummy_inst(WidgetKind::NowPlaying, 2, 1), Some(&snap), 82_000, None, None, |i| {
        if i == 1 { HitVisual { hover_t: 1.0, pressed: false, focused: false } } else { HitVisual::default() }
    });
    save_canvas_png(&c, &out.join("now-playing.png"));
    let c = Canvas::new(340, 170, 96).unwrap();
    let noseek = MediaSnapshot {
        generation: 2, track_key: "k2".into(), title: "Radio Stream".into(), artist: "Ambient FM".into(),
        app_id: "chrome.exe".into(), playing: true, pos_ms: 14_000, len_ms: 0,
        can_seek: false, can_prev: false, can_next: false, can_play_pause: true,
        pinned_missing: true, ..MediaSnapshot::default()
    };
    render_media::render_now_playing(&c, &pal, &dummy_inst(WidgetKind::NowPlaying, 2, 1), Some(&noseek), 14_000, None, None, no_vis);
    save_canvas_png(&c, &out.join("now-playing-noseek.png"));

    // 6. timer-calendar.png (side-by-side composite)
    let left = Canvas::new(320, 190, 96).unwrap();
    let timer = TimerState { id: "t1".into(), duration_secs: 1500, remaining_ms: 930_000, running: false, deadline_utc_ms: 0, run_id: 1, notified_run_id: 0 };
    render_a::render_timer(&left, &pal, &dummy_inst(WidgetKind::Timer, 2, 1), &timer, no_vis);
    let right = Canvas::new(320, 290, 96).unwrap();
    let cal = CalendarState { viewed: (2027, 5), last_today: (2027, 5, 15), monday_first: true };
    render_b::render_month(&right, &pal, &dummy_inst(WidgetKind::Month, 2, 2), &cal, no_vis);
    let comp = Canvas::new(664, 310, 96).unwrap();
    comp.blit_canvas(&left, 8, 60);
    comp.blit_canvas(&right, 336, 10);
    save_canvas_png(&comp, &out.join("timer-calendar.png"));
}
