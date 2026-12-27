//! Multi-size background WIC decoder for the active media cover image (square Fill crop, generation-guarded).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    cell::RefCell,
    collections::HashMap,
    path::Path,
    ptr,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicIsize, AtomicU64, Ordering::Relaxed},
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
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{PostMessageW, WM_APP}};
use super::photo_cache::CachedPhoto;

pub(crate) const WM_MEDIA_COVER_READY: u32 = WM_APP + 42;
static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn set_notify_hwnd(hwnd: isize) {
    NOTIFY_HWND.store(hwnd, Relaxed);
}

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
                let h = NOTIFY_HWND.load(Relaxed);
                if h != 0 {
                    unsafe { PostMessageW(h as HWND, WM_MEDIA_COVER_READY, 0, 0); }
                }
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

enum CoverSlot {
    Loading,
    Ready(Option<CachedPhoto>),
}

#[derive(Default)]
struct CoverCache {
    active_file: String,
    epoch: u64,
    slots: HashMap<(u32, u32), CoverSlot>,
}

enum LookupResult {
    Hit(Option<CachedPhoto>),
    Pending,
    Enqueue(u64),
}

impl CoverCache {
    fn lookup_or_begin(&mut self, cover_file: &str, w: u32, h: u32, bump_epoch: impl FnOnce() -> u64) -> LookupResult {
        if self.active_file != cover_file {
            self.epoch = bump_epoch();
            self.active_file = cover_file.to_string();
            self.slots.clear();
        }
        match self.slots.get(&(w, h)) {
            Some(CoverSlot::Ready(photo)) => LookupResult::Hit(photo.clone()),
            Some(CoverSlot::Loading) => LookupResult::Pending,
            None => {
                self.slots.insert((w, h), CoverSlot::Loading);
                LookupResult::Enqueue(self.epoch)
            }
        }
    }

    fn store_done(&mut self, cover_file: &str, epoch: u64, w: u32, h: u32, photo: Option<CachedPhoto>) -> bool {
        if self.active_file != cover_file || self.epoch != epoch { return false; }
        self.slots.insert((w, h), CoverSlot::Ready(photo));
        true
    }

    fn clear(&mut self) {
        self.active_file.clear();
        self.epoch = 0;
        self.slots.clear();
    }
}

thread_local! {
    static CACHE: RefCell<CoverCache> = RefCell::new(CoverCache::default());
}

/// Returns the cached cover bitmap for `(cover_file, w, h)` or enqueues a background decode without evicting sibling sizes.
pub(crate) fn get_or_request(cover_file: &str, w: u32, h: u32) -> Option<CachedPhoto> {
    if cover_file.is_empty() || !is_safe_asset_id(cover_file) || w == 0 || h == 0 {
        return None;
    }
    let wkr = worker();
    let res = CACHE.with_borrow_mut(|c| {
        c.lookup_or_begin(cover_file, w, h, || wkr.epoch.fetch_add(1, Relaxed) + 1)
    });
    match res {
        LookupResult::Hit(photo) => photo,
        LookupResult::Pending => None,
        LookupResult::Enqueue(epoch) => {
            let key = CoverKey { cover_file: cover_file.to_string(), w, h };
            let _ = wkr.tx.send(Job { epoch, key });
            None
        }
    }
}

/// Polls the background cover decoder and returns `true` when a fresh bitmap arrived for the active cover file.
pub(crate) fn poll_ready() -> bool {
    let wkr = worker();
    let cur = wkr.epoch.load(Relaxed);
    let mut updated = false;
    let Ok(rx) = wkr.rx.lock() else { return false; };
    while let Ok(done) = rx.try_recv() {
        if done.epoch != cur { continue; }
        CACHE.with_borrow_mut(|c| {
            if c.store_done(&done.key.cover_file, done.epoch, done.key.w, done.key.h, done.photo) {
                updated = true;
            }
        });
    }
    updated
}

pub(crate) fn clear() {
    worker().epoch.fetch_add(1, Relaxed);
    CACHE.with_borrow_mut(CoverCache::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy(tag: u8) -> CachedPhoto {
        CachedPhoto { w: 1, h: 1, bgra: Arc::new(vec![tag, tag, tag, 255]) }
    }

    #[test]
    fn multi_size_requests_share_epoch_and_switch_clears_prior_sizes() {
        let mut next_ep = 1u64;
        let mut bump = || { next_ep += 1; next_ep };
        let mut c = CoverCache::default();

        let LookupResult::Enqueue(ep1) = c.lookup_or_begin("cover_a.png", 56, 56, &mut bump) else { panic!("expected enqueue 56") };
        let LookupResult::Enqueue(ep2) = c.lookup_or_begin("cover_a.png", 36, 36, &mut bump) else { panic!("expected enqueue 36") };
        assert_eq!(ep1, ep2, "sibling sizes for same track must share one epoch");
        assert!(matches!(c.lookup_or_begin("cover_a.png", 56, 56, &mut bump), LookupResult::Pending));

        assert!(c.store_done("cover_a.png", ep1, 56, 56, Some(dummy(1))));
        assert!(c.store_done("cover_a.png", ep2, 36, 36, Some(dummy(2))));
        let LookupResult::Hit(Some(p56)) = c.lookup_or_begin("cover_a.png", 56, 56, &mut bump) else { panic!("hit 56") };
        let LookupResult::Hit(Some(p36)) = c.lookup_or_begin("cover_a.png", 36, 36, &mut bump) else { panic!("hit 36") };
        assert_eq!(p56.bgra[0], 1);
        assert_eq!(p36.bgra[0], 2);

        // Switching to a new cover file bumps epoch, clears old sizes, and rejects stale completions.
        let LookupResult::Enqueue(ep_b) = c.lookup_or_begin("cover_b.png", 56, 56, &mut bump) else { panic!("expected enqueue b") };
        assert!(ep_b > ep1);
        assert!(!c.store_done("cover_a.png", ep1, 56, 56, Some(dummy(9))));
        assert!(matches!(c.lookup_or_begin("cover_b.png", 36, 36, &mut bump), LookupResult::Enqueue(e) if e == ep_b));
    }
}
