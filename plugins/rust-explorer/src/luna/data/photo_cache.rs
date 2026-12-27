//! Background WIC photo decoder with EXIF orientation, Fill crop, 2-worker pool, and generation guard (B05, B11).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ptr,
    sync::{Arc, OnceLock, mpsc::{self, Receiver, Sender}},
};
use winrust_common::luna::assets::{asset_path, crop_source_rect, is_safe_asset_id, validate_dimensions};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::GENERIC_READ, Graphics::Imaging::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, StructuredStorage::{PROPVARIANT, PropVariantClear}},
            Variant::VT_UI2,
        },
    },
};

const WORKER_COUNT: usize = 2;
const MAX_CACHED: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PhotoKey { pub asset_id: String, pub w: u32, pub h: u32, pub crop_x: u8, pub crop_y: u8, pub zoom: u16 }
#[derive(Clone)]
pub(crate) struct CachedPhoto { pub w: u32, pub h: u32, pub bgra: Arc<Vec<u8>> }
#[derive(Clone)]
pub(crate) enum PhotoStatus { Loading, Ready(CachedPhoto), Reloading(CachedPhoto), Failed }
struct Job { epoch: u64, key: PhotoKey }
struct Done { epoch: u64, key: PhotoKey, photo: Option<CachedPhoto> }
struct Pool { tx: Sender<Job>, rx: std::sync::Mutex<Receiver<Done>>, asset_epochs: Arc<std::sync::Mutex<HashMap<String, u64>>> }

fn asset_epoch(map: &std::sync::Mutex<HashMap<String, u64>>, asset_id: &str) -> u64 {
    map.lock().ok().and_then(|m| m.get(asset_id).copied()).unwrap_or(1)
}

fn bump_asset_epoch(map: &std::sync::Mutex<HashMap<String, u64>>, asset_id: &str) -> u64 {
    let Ok(mut m) = map.lock() else { return 1; };
    let next = m.get(asset_id).copied().unwrap_or(1).wrapping_add(1).max(1);
    m.insert(asset_id.to_string(), next);
    next
}

fn pool() -> &'static Pool {
    static POOL: OnceLock<Pool> = OnceLock::new();
    POOL.get_or_init(|| {
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (done_tx, done_rx) = mpsc::channel::<Done>();
        let job_rx = Arc::new(std::sync::Mutex::new(job_rx));
        let asset_epochs = Arc::new(std::sync::Mutex::new(HashMap::<String, u64>::new()));
        for _ in 0..WORKER_COUNT {
            let rx = Arc::clone(&job_rx);
            let tx = done_tx.clone();
            let epochs = Arc::clone(&asset_epochs);
            std::thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                while let Some(job) = rx.lock().ok().and_then(|r| r.recv().ok()) {
                    if job.epoch != asset_epoch(&epochs, &job.key.asset_id) { continue; }
                    let photo = decode_photo(&job.key);
                    if job.epoch != asset_epoch(&epochs, &job.key.asset_id) { continue; }
                    let _ = tx.send(Done { epoch: job.epoch, key: job.key, photo });
                }
            });
        }
        Pool { tx: job_tx, rx: std::sync::Mutex::new(done_rx), asset_epochs }
    })
}

thread_local! {
    static CACHE: RefCell<HashMap<PhotoKey, PhotoStatus>> = RefCell::new(HashMap::new());
    static ORDER: RefCell<VecDeque<PhotoKey>> = const { RefCell::new(VecDeque::new()) };
}

fn exif_transform(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let mut orient = 1u16;
    unsafe {
        if let Ok(reader) = frame.GetMetadataQueryReader() {
            for query in [windows::core::w!("/app1/ifd/{ushort=274}"), windows::core::w!("/ifd/{ushort=274}")] {
                let mut var = PROPVARIANT::default();
                if reader.GetMetadataByName(query, &mut var).is_ok() {
                    if (*var.Anonymous.Anonymous).vt == VT_UI2 {
                        orient = (*var.Anonymous.Anonymous).Anonymous.uiVal;
                    }
                    let _ = PropVariantClear(&mut var);
                    if orient != 1 { break; }
                }
            }
        }
    }
    match orient {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
        6 => WICBitmapTransformRotate90,
        7 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
        8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

fn decode_photo(key: &PhotoKey) -> Option<CachedPhoto> {
    if !is_safe_asset_id(&key.asset_id) || key.w == 0 || key.h == 0 { return None; }
    let path = asset_path(&key.asset_id)?;
    let meta = std::fs::metadata(&path).ok()?;
    let byte_len = meta.len() as usize;
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide = HSTRING::from(path.to_string_lossy().as_ref());
        let dec = factory.CreateDecoderFromFilename(&wide, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut fw, mut fh) = (0u32, 0u32);
        frame.GetSize(&mut fw, &mut fh).ok()?;
        validate_dimensions(byte_len, fw, fh).ok()?;

        let xf = exif_transform(&frame);
        let oriented: IWICBitmapSource = if xf != WICBitmapTransformRotate0 {
            let rot = factory.CreateBitmapFlipRotator().ok()?;
            rot.Initialize(&frame, xf).ok()?;
            windows_core::Interface::cast(&rot).ok()?
        } else {
            windows_core::Interface::cast(&frame).ok()?
        };
        let (mut sw, mut sh) = (0u32, 0u32);
        oriented.GetSize(&mut sw, &mut sh).ok()?;
        if sw == 0 || sh == 0 { return None; }

        let [cx, cy, cw, ch] = crop_source_rect(sw, sh, key.w, key.h, key.crop_x, key.crop_y, key.zoom);
        let clip_rect = WICRect {
            X: cx.floor().clamp(0.0, sw.saturating_sub(1) as f32) as i32,
            Y: cy.floor().clamp(0.0, sh.saturating_sub(1) as f32) as i32,
            Width: cw.round().max(1.0).min(sw as f32) as i32,
            Height: ch.round().max(1.0).min(sh as f32) as i32,
        };
        let clip_w = clip_rect.Width.min(sw as i32 - clip_rect.X).max(1);
        let clip_h = clip_rect.Height.min(sh as i32 - clip_rect.Y).max(1);
        let safe_rect = WICRect { X: clip_rect.X, Y: clip_rect.Y, Width: clip_w, Height: clip_h };

        let clipper = factory.CreateBitmapClipper().ok()?;
        clipper.Initialize(&oriented, &safe_rect).ok()?;
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&clipper, key.w, key.h, WICBitmapInterpolationModeFant).ok()?;
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;

        let stride = key.w.checked_mul(4)?;
        let len = (stride as usize).checked_mul(key.h as usize)?;
        let mut bgra = vec![0u8; len];
        conv.CopyPixels(ptr::null(), stride, &mut bgra).ok()?;
        Some(CachedPhoto { w: key.w, h: key.h, bgra: Arc::new(bgra) })
    }
}

/// Returns cached status for `key` and `(true)` when a new decode job was enqueued.
pub(crate) fn get_or_request_tracked(key: PhotoKey) -> (PhotoStatus, bool) {
    if !is_safe_asset_id(&key.asset_id) || key.w == 0 || key.h == 0 {
        return (PhotoStatus::Failed, false);
    }
    if let Some(st) = CACHE.with_borrow(|c| c.get(&key).cloned()) { return (st, false); }
    CACHE.with_borrow_mut(|c| { c.insert(key.clone(), PhotoStatus::Loading); });
    ORDER.with_borrow_mut(|o| {
        o.push_back(key.clone());
        while o.len() > MAX_CACHED {
            if let Some(old) = o.pop_front() { CACHE.with_borrow_mut(|c| { c.remove(&old); }); }
        }
    });
    let p = pool();
    let _ = p.tx.send(Job { epoch: asset_epoch(&p.asset_epochs, &key.asset_id), key });
    (PhotoStatus::Loading, true)
}

#[allow(dead_code)]
pub(crate) fn get_or_request(key: PhotoKey) -> PhotoStatus { get_or_request_tracked(key).0 }

/// Drains completed decode jobs from the worker pool and returns keys ready to repaint.
pub(crate) fn poll_ready() -> Vec<PhotoKey> {
    let p = pool();
    let mut ready = Vec::new();
    let Ok(rx) = p.rx.lock() else { return ready; };
    while let Ok(done) = rx.try_recv() {
        if done.epoch != asset_epoch(&p.asset_epochs, &done.key.asset_id) { continue; }
        let status = done.photo.map_or(PhotoStatus::Failed, PhotoStatus::Ready);
        CACHE.with_borrow_mut(|c| { c.insert(done.key.clone(), status); });
        ready.push(done.key);
    }
    ready
}

/// Transitions matching cached entries to `Reloading` (keeping old bitmap visible) and drops non-ready ones.
pub(crate) fn invalidate_entries(cache: &mut HashMap<PhotoKey, PhotoStatus>, only_asset: Option<&str>) -> Vec<PhotoKey> {
    let keys: Vec<PhotoKey> = cache.keys()
        .filter(|k| only_asset.is_none_or(|a| k.asset_id == a))
        .cloned()
        .collect();
    let mut redecode = Vec::new();
    for k in keys {
        if let Some(PhotoStatus::Ready(pic) | PhotoStatus::Reloading(pic)) = cache.remove(&k) {
            cache.insert(k.clone(), PhotoStatus::Reloading(pic));
            redecode.push(k);
        }
    }
    redecode
}

/// Invalidates only `asset_id`, keeping its old bitmap displayed while replacement decodes (A08).
pub(crate) fn invalidate_asset(asset_id: &str) -> bool {
    if asset_id.is_empty() { return false; }
    let p = pool();
    let epoch = bump_asset_epoch(&p.asset_epochs, asset_id);
    let redecode = CACHE.with_borrow_mut(|c| invalidate_entries(c, Some(asset_id)));
    let enqueued = !redecode.is_empty();
    for key in redecode {
        let _ = p.tx.send(Job { epoch, key });
    }
    enqueued
}

/// Invalidates all cached assets while preserving old bitmaps until replacement decodes finish (A08).
pub(crate) fn invalidate_all_keeping_old() {
    let p = pool();
    let redecode = CACHE.with_borrow_mut(|c| invalidate_entries(c, None));
    let mut bumped: HashMap<String, u64> = HashMap::new();
    for key in redecode {
        let epoch = *bumped.entry(key.asset_id.clone()).or_insert_with(|| bump_asset_epoch(&p.asset_epochs, &key.asset_id));
        let _ = p.tx.send(Job { epoch, key });
    }
}
