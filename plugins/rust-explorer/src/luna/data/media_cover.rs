//! Single-slot background WIC decoder for the active media cover image (square Fill crop, generation-guarded).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    cell::RefCell,
    path::Path,
    ptr,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, Sender},
    },
};
use winrust_common::luna::{assets::{crop_source_rect, is_safe_asset_id, validate_dimensions}, media};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
};
use super::photo_cache::CachedPhoto;

#[derive(Clone, PartialEq, Eq)]
struct CoverKey {
    cover_file: String,
    w: u32,
    h: u32,
}

struct Job { epoch: u64, key: CoverKey }
struct Done { epoch: u64, key: CoverKey, photo: Option<CachedPhoto> }

struct Worker {
    tx: Sender<Job>,
    rx: std::sync::Mutex<Receiver<Done>>,
    epoch: Arc<AtomicU64>,
}

fn worker() -> &'static Worker {
    static W: OnceLock<Worker> = OnceLock::new();
    W.get_or_init(|| {
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (done_tx, done_rx) = mpsc::channel::<Done>();
        let epoch = Arc::new(AtomicU64::new(1));
        let g = Arc::clone(&epoch);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            while let Ok(job) = job_rx.recv() {
                if job.epoch != g.load(Relaxed) { continue; }
                let photo = media::media_cover_path(&job.key.cover_file)
                    .and_then(|p| decode_cover_file(&p, job.key.w, job.key.h));
                if job.epoch != g.load(Relaxed) { continue; }
                let _ = done_tx.send(Done { epoch: job.epoch, key: job.key, photo });
            }
        });
        Worker { tx: job_tx, rx: std::sync::Mutex::new(done_rx), epoch }
    })
}

fn decode_cover_file(path: &Path, w: u32, h: u32) -> Option<CachedPhoto> {
    if w == 0 || h == 0 { return None; }
    let byte_len = std::fs::metadata(path).ok()?.len() as usize;
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide = HSTRING::from(path.to_string_lossy().as_ref());
        let dec = factory.CreateDecoderFromFilename(&wide, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut sw, mut sh) = (0u32, 0u32);
        frame.GetSize(&mut sw, &mut sh).ok()?;
        if sw == 0 || sh == 0 { return None; }
        validate_dimensions(byte_len, sw, sh).ok()?;

        let [cx, cy, cw, ch] = crop_source_rect(sw, sh, w, h, 50, 50, 100);
        let rx = cx.floor().clamp(0.0, sw.saturating_sub(1) as f32) as i32;
        let ry = cy.floor().clamp(0.0, sh.saturating_sub(1) as f32) as i32;
        let rw = cw.round().max(1.0).min((sw as i32 - rx).max(1) as f32) as i32;
        let rh = ch.round().max(1.0).min((sh as i32 - ry).max(1) as f32) as i32;
        let clip = factory.CreateBitmapClipper().ok()?;
        clip.Initialize(&frame, &WICRect { X: rx, Y: ry, Width: rw, Height: rh }).ok()?;
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&clip, w, h, WICBitmapInterpolationModeFant).ok()?;
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let stride = w.checked_mul(4)?;
        let mut bgra = vec![0u8; (stride as usize).checked_mul(h as usize)?];
        conv.CopyPixels(ptr::null(), stride, &mut bgra).ok()?;
        Some(CachedPhoto { w, h, bgra: Arc::new(bgra) })
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<(CoverKey, Option<CachedPhoto>, bool)>> = const { RefCell::new(None) };
}

/// Returns the cached cover bitmap or enqueues a single background decode if `cover_file`/size changed.
pub(crate) fn get_or_request(cover_file: &str, w: u32, h: u32) -> Option<CachedPhoto> {
    if cover_file.is_empty() || !is_safe_asset_id(cover_file) || w == 0 || h == 0 {
        return None;
    }
    let key = CoverKey { cover_file: cover_file.to_string(), w, h };
    let hit = ACTIVE.with_borrow(|a| {
        if let Some((k, photo, _)) = a.as_ref() {
            if k == &key { return Some(photo.clone()); }
        }
        None
    });
    if let Some(p) = hit { return p; }
    let wkr = worker();
    let epoch = wkr.epoch.fetch_add(1, Relaxed) + 1;
    ACTIVE.with_borrow_mut(|a| *a = Some((key.clone(), None, true)));
    let _ = wkr.tx.send(Job { epoch, key });
    None
}

/// Polls the background cover decoder and returns `true` when a fresh bitmap arrived.
pub(crate) fn poll_ready() -> bool {
    let wkr = worker();
    let cur = wkr.epoch.load(Relaxed);
    let mut updated = false;
    let Ok(rx) = wkr.rx.lock() else { return false; };
    while let Ok(done) = rx.try_recv() {
        if done.epoch != cur { continue; }
        ACTIVE.with_borrow_mut(|a| {
            if let Some((k, slot, pending)) = a.as_mut() {
                if k == &done.key {
                    *slot = done.photo;
                    *pending = false;
                    updated = true;
                }
            }
        });
    }
    updated
}

pub(crate) fn clear() {
    worker().epoch.fetch_add(1, Relaxed);
    ACTIVE.with_borrow_mut(|a| *a = None);
}
