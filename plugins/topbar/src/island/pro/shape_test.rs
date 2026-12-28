//! Tests for wavy bottom-edge silhouette masking, cover cache recovery, and masked island rendering.

use super::*;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDisposeImage, GdipSaveImageToFile, GdiplusStartup,
    GdiplusStartupInput, GpBitmap, GpImage,
};
use windows_sys::core::GUID;

const PNG_CLSID: GUID = GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
const PIXEL_FMT_32BPP_PARGB: i32 = 0x000E_200B;

pub(super) fn ensure_gp() -> usize {
    let mut tok = 0usize;
    let inp = GdiplusStartupInput { GdiplusVersion: 1, ..unsafe { zeroed() } };
    unsafe { GdiplusStartup(&mut tok, &inp, null_mut()); }
    tok
}

pub(super) unsafe fn make_sample_cover_png() -> Vec<u8> {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let sz = 64i32;
    let mut px = vec![0u32; (sz * sz) as usize];
    for y in 0..sz {
        for x in 0..sz {
            let u = x as f32 / sz as f32;
            let v = y as f32 / sz as f32;
            let dx = u - 0.52;
            let dy = v - 0.44;
            let dist = (dx * dx + dy * dy).sqrt();
            let (mut r, mut g, mut b) = (
                (40.0 + 210.0 * u * (1.0 - v * 0.4)) as u8,
                (18.0 + 60.0 * (1.0 - dist).max(0.0) + 95.0 * v) as u8,
                (68.0 + 170.0 * (1.0 - u) * v + 45.0 * (1.0 - v)) as u8,
            );
            if dist < 0.24 && dist > 0.16 {
                (r, g, b) = (255, 224, 150);
            } else if dist <= 0.16 {
                (r, g, b) = (255, 80, 96);
            }
            px[(y * sz + x) as usize] = 0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("winrust-m6-cover-{}-{id}.png", std::process::id()));
    let mut img: *mut GpBitmap = null_mut();
    assert_eq!(GdipCreateBitmapFromScan0(sz, sz, sz * 4, PIXEL_FMT_32BPP_PARGB, px.as_mut_ptr().cast(), &mut img), 0);
    let wpath = wide(&tmp.to_string_lossy());
    assert_eq!(GdipSaveImageToFile(img as *mut GpImage, wpath.as_ptr(), &PNG_CLSID, null()), 0);
    GdipDisposeImage(img as *mut GpImage);
    let bytes = std::fs::read(&tmp).expect("read generated cover png");
    let _ = std::fs::remove_file(&tmp);
    bytes
}

pub(super) unsafe fn render_masked_island(
    w: i32,
    h: i32,
    radius: f32,
    backdrop: u32,
    wave_opt: Option<shape::WaveSpec>,
    draw_content: impl FnOnce(HDC, i32, i32),
) -> Vec<u32> {
    let inset = sc(1).max(1) as f32;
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

    px.fill(0);
    if let Some(wv) = wave_opt {
        shape::fill_wavy_mask(dc, w, h, radius, false, wv);
    } else {
        pill_mask(dc, w, h, radius, false);
    }
    GdiFlush();
    let mask: Vec<u8> = px.iter().map(|&p| ((p >> 8) & 0xFF) as u8).collect();

    let dib = |c: u32| (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
    px.fill(dib(wave::CARD_LINE));
    let bg_argb = 0xFF00_0000 | dib(wave::OLED_BG);
    if let Some(wv) = wave_opt {
        shape::fill_wavy_body(dc, w, h, radius, false, inset, bg_argb, wv);
    } else {
        gp_rounded(dc, inset, inset, w as f32 - 2.0 * inset, h as f32 - 2.0 * inset, (radius - 2.0 * inset).max(1.0), false, bg_argb);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    winrust_common::dwrite::begin_text_frame(dc, w, h);
    draw_content(dc, w, h);
    if let Some(wv) = wave_opt {
        shape::stroke_wavy_edge(dc, w, h, radius, false, inset, wv);
    }
    winrust_common::dwrite::finish_text_frame();
    GdiFlush();

    let br = (backdrop >> 16) & 0xFF;
    let bg = (backdrop >> 8) & 0xFF;
    let bb = backdrop & 0xFF;
    let out: Vec<u32> = px.iter().zip(mask.iter()).map(|(&p, &a)| {
        let a = a as u32;
        let inv = 255 - a;
        let r = (((p >> 16) & 0xFF) * a + br * inv) / 255;
        let g = (((p >> 8) & 0xFF) * a + bg * inv) / 255;
        let b = ((p & 0xFF) * a + bb * inv) / 255;
        0xFF00_0000 | (r << 16) | (g << 8) | b
    }).collect();

    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), scr);
    out
}

#[test]
fn wavy_silhouette_mask_is_transparent_below_crests() {
    let _guard = cover_test_lock();
    viz::clear_for_test();
    let _gp = ensure_gp();
    SCALE.set(1.0);
    let zero = [0.0f32; winrust_common::luna::audio_fft::NUM_BANDS];
    for (x0, x1) in [(19.0, 233.0), (26.0, 614.0)] {
        let pts = viz::wavy_bottom_points_from_spectrum(x0, x1, 38.5, 4.5, 0.7, 2.5, &zero, 0.0, false);
        assert!(pts.len() >= 16);
        assert!(pts.iter().all(|&(x, y)| x.is_finite() && y.is_finite()), "wave points must never contain NaN/Inf");
        assert!((pts[0].1 - 38.5).abs() < 1e-3 && (pts.last().unwrap().1 - 38.5).abs() < 1e-3);
    }
    unsafe {
        let (w, h) = (252i32, 44i32);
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
        px.fill(0);
        let wv = shape::WaveSpec { color: rgb(255, 59, 71), amp: 4.5, phase: 0.7, alpha: 240, drop_room: 0.0, reactive: false };
        shape::fill_wavy_mask(dc, w, h, 38.0, false, wv);
        GdiFlush();

        let mut bottom_transparent = 0usize;
        let mut min_y = h;
        let mut max_y = 0;
        for x in 30..222 {
            if ((px[((h - 1) * w + x) as usize] >> 8) & 0xFF) == 0 {
                bottom_transparent += 1;
            }
            let mut lowest = 0;
            for y in 0..h {
                if ((px[(y * w + x) as usize] >> 8) & 0xFF) > 128 {
                    lowest = y;
                }
            }
            min_y = min_y.min(lowest);
            max_y = max_y.max(lowest);
        }
        assert!(bottom_transparent > 10, "bottom edge must be transparent under wave crests, got {bottom_transparent}");
        assert!(max_y - min_y >= 4, "lowest opaque y must undulate by >= 4 px, got min={min_y} max={max_y}");

        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), scr);
    }
}

pub(super) fn cover_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn cover_cache_recovers_after_initial_miss() {
    let _guard = cover_test_lock();
    let _gp = ensure_gp();
    unsafe {
        let first = luna_view::cached_cover_image("late-cover-track", "");
        assert!(first.is_null(), "missing cover should initially return null");
        let png = make_sample_cover_png();
        crate::luna::media_pub::seed_cover_bytes_for_test("late-cover-track", png);
        let second = luna_view::cached_cover_image("late-cover-track", "");
        assert!(!second.is_null(), "cover cache must not negative-cache initial misses");
    }
}

#[test]
fn vibrant_cover_color_extracts_dominant_hue_and_handles_monochrome() {
    let mut red_dom = vec![(220u8, 40, 50); 10];
    red_dom.push((40, 110, 220));
    let c_red = shape::pick_vibrant_rgb(&red_dom).expect("red cover color");
    let (r, g, b) = (c_red & 0xFF, (c_red >> 8) & 0xFF, (c_red >> 16) & 0xFF);
    assert!(r > g + 80 && r > b + 80, "expected red dominant, got ({r},{g},{b})");

    let dark_blue = vec![(12u8, 32, 96); 12];
    let c_blue = shape::pick_vibrant_rgb(&dark_blue).expect("boosted blue");
    let (r, _g, b) = (c_blue & 0xFF, (c_blue >> 8) & 0xFF, (c_blue >> 16) & 0xFF);
    assert!(b >= 180 && b > r + 60, "dark blue must be boosted for OLED, got b={b} r={r}");

    let mono = vec![(0u8, 0, 0), (64, 64, 64), (180, 180, 180), (255, 255, 255)];
    assert_eq!(shape::pick_vibrant_rgb(&mono), None);
}

#[test]
fn cover_accent_color_samples_loaded_cover_png() {
    let _guard = cover_test_lock();
    let _gp = ensure_gp();
    unsafe {
        let png = make_sample_cover_png();
        crate::luna::media_pub::seed_cover_bytes_for_test("cover-hue-track", png);
        let col = luna_view::cover_accent_color("cover-hue-track", "");
        assert!(col.is_some_and(|c| c != 0), "expected non-zero dominant cover color");
    }
}
