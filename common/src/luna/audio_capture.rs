//! Refcounted WASAPI shared-mode loopback singleton (`#[cfg(feature = "audio")]`) (C10).
//! Never opens microphone (`eCapture`), never saves audio, releases `IAudioClient` when idle/suspended.
#![allow(non_snake_case)]
use std::{
    sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, Ordering}},
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
            IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
            WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
        },
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    },
    core::GUID,
};

use super::audio_fft::{AudioStatus, FftAnalyzer, SpectrumFrame};

const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

struct SharedState {
    subscribers: usize,
    suspended: bool,
    frame: SpectrumFrame,
    stop: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
}

impl SharedState {
    fn new() -> Self {
        Self { subscribers: 0, suspended: false, frame: SpectrumFrame::default(), stop: None, worker: None }
    }
}

fn state() -> &'static Mutex<SharedState> {
    static STATE: OnceLock<Mutex<SharedState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(SharedState::new()))
}

fn reconcile_worker(st: &mut SharedState) -> Option<JoinHandle<()>> {
    let want_run = st.subscribers > 0 && !st.suspended;
    if want_run && st.worker.is_none() {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        st.frame.status = AudioStatus::Running;
        st.stop = Some(stop);
        st.worker = Some(thread::spawn(move || capture_loop(stop_t)));
        None
    } else if !want_run {
        if let Some(stop) = st.stop.take() { stop.store(true, Ordering::Release); }
        let handle = st.worker.take();
        st.frame = SpectrumFrame {
            status: if st.suspended { AudioStatus::Suspended } else { AudioStatus::Idle },
            ..SpectrumFrame::default()
        };
        handle
    } else {
        None
    }
}

fn set_status(status: AudioStatus) {
    if let Ok(mut st) = state().lock() {
        st.frame = SpectrumFrame { status, ..SpectrumFrame::default() };
    }
}

fn decode_mix_format(pwfx: *const WAVEFORMATEX) -> Option<(f32, usize, u16, bool)> {
    let wf = unsafe { &*pwfx };
    let sr = wf.nSamplesPerSec as f32;
    let ch = wf.nChannels as usize;
    let bits = wf.wBitsPerSample;
    if ch == 0 || sr <= 0.0 { return None; }
    let is_float = match wf.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT => bits == 32,
        WAVE_FORMAT_PCM => false,
        WAVE_FORMAT_EXTENSIBLE => {
            let ext = unsafe { &*(pwfx as *const WAVEFORMATEXTENSIBLE) };
            let sub = unsafe { std::ptr::addr_of!(ext.SubFormat).read_unaligned() };
            if sub == SUBTYPE_IEEE_FLOAT { bits == 32 }
            else if sub == SUBTYPE_PCM { false }
            else { return None; }
        }
        _ => return None,
    };
    Some((sr, ch, bits, is_float))
}

fn downmix_mono(bytes: &[u8], frames: usize, ch: usize, bits: u16, is_float: bool, out: &mut Vec<f32>) {
    out.clear();
    out.reserve(frames);
    let step = (bits as usize / 8).max(1);
    for f in 0..frames {
        let mut sum = 0.0f32;
        for c in 0..ch {
            let off = (f * ch + c) * step;
            if off + step > bytes.len() { break; }
            let s = if is_float && step == 4 {
                f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
            } else if !is_float && step == 2 {
                i16::from_le_bytes([bytes[off], bytes[off + 1]]) as f32 / 32768.0
            } else if !is_float && step == 4 {
                i32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as f32 / 2147483648.0
            } else {
                0.0
            };
            sum += s;
        }
        out.push(sum / ch as f32);
    }
}

fn capture_loop(stop: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res = run_loopback(&stop);
        if res.is_err() && !stop.load(Ordering::Acquire) {
            set_status(AudioStatus::Unavailable);
        }
        CoUninitialize();
    }
}

unsafe fn run_loopback(stop: &AtomicBool) -> windows::core::Result<()> {
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };
    let mix_ptr = unsafe { client.GetMixFormat()? };
    let fmt = decode_mix_format(mix_ptr);
    let init_res = unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 200_000, 0, mix_ptr, None) };
    unsafe { CoTaskMemFree(Some(mix_ptr.cast())) };
    init_res?;
    let Some((sr, ch, bits, is_float)) = fmt else {
        set_status(AudioStatus::Unavailable);
        return Ok(());
    };
    let capture: IAudioCaptureClient = unsafe { client.GetService()? };
    unsafe { client.Start()? };

    let mut analyzer = FftAnalyzer::new(sr);
    let mut mono = Vec::with_capacity(2048);
    let mut zero_buf = vec![0.0f32; 512];
    while !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(16));
        let mut got_audio = false;
        while let Ok(pkt) = unsafe { capture.GetNextPacketSize() } {
            if pkt == 0 { break; }
            let mut data_ptr = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            if unsafe { capture.GetBuffer(&mut data_ptr, &mut frames, &mut flags, None, None) }.is_err() {
                break;
            }
            got_audio = true;
            let dt_ms = (frames as f32 / sr) * 1000.0;
            let frame = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data_ptr.is_null() {
                let n = (frames as usize).min(zero_buf.len());
                if zero_buf.len() < frames as usize { zero_buf.resize(frames as usize, 0.0); }
                analyzer.process_samples(&zero_buf[..n.max(1)], dt_ms)
            } else {
                let byte_len = frames as usize * ch * (bits as usize / 8);
                let bytes = unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                downmix_mono(bytes, frames as usize, ch, bits, is_float, &mut mono);
                analyzer.process_samples(&mono, dt_ms)
            };
            let _ = unsafe { capture.ReleaseBuffer(frames) };
            if stop.load(Ordering::Acquire) { break; }
            if let Ok(mut st) = state().lock() { st.frame = frame; }
        }
        if !got_audio {
            if stop.load(Ordering::Acquire) { break; }
            let frame = analyzer.process_samples(&[], 16.0);
            if let Ok(mut st) = state().lock() { st.frame = frame; }
        }
    }
    let _ = unsafe { client.Stop() };
    Ok(())
}

pub struct AudioSubscription {
    _private: (),
}

impl AudioSubscription {
    pub fn snapshot(&self) -> SpectrumFrame { AudioAnalyzer::snapshot() }
}

impl Drop for AudioSubscription {
    fn drop(&mut self) {
        let handle = state().lock().ok().and_then(|mut st| {
            st.subscribers = st.subscribers.saturating_sub(1);
            reconcile_worker(&mut st)
        });
        if let Some(h) = handle { let _ = h.join(); }
    }
}

pub struct AudioAnalyzer;

impl AudioAnalyzer {
    pub fn subscribe() -> AudioSubscription {
        if let Ok(mut st) = state().lock() {
            st.subscribers = st.subscribers.saturating_add(1);
            let _ = reconcile_worker(&mut st);
        }
        AudioSubscription { _private: () }
    }

    pub fn set_suspended(suspended: bool) {
        let handle = state().lock().ok().and_then(|mut st| {
            if st.suspended != suspended {
                st.suspended = suspended;
                reconcile_worker(&mut st)
            } else {
                None
            }
        });
        if let Some(h) = handle { let _ = h.join(); }
    }

    pub fn snapshot() -> SpectrumFrame {
        state().lock().map(|st| st.frame.clone()).unwrap_or_default()
    }

    pub fn status() -> AudioStatus {
        state().lock().map(|st| st.frame.status).unwrap_or(AudioStatus::Unavailable)
    }

    pub fn subscriber_count() -> usize {
        state().lock().map(|st| st.subscribers).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn stop_never_deadlocks_under_lock_contention() {
        let shared = Arc::new(Mutex::new(SharedState::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let shared_t = Arc::clone(&shared);
        let handle = thread::spawn(move || {
            while !stop_t.load(Ordering::Acquire) {
                if let Ok(mut st) = shared_t.lock() {
                    st.frame.rms = 0.5;
                }
                thread::yield_now();
            }
            if let Ok(mut st) = shared_t.lock() {
                st.frame.status = AudioStatus::Idle;
            }
        });
        {
            let mut st = shared.lock().unwrap();
            st.subscribers = 0;
            st.stop = Some(stop);
            st.worker = Some(handle);
        }
        let t0 = Instant::now();
        let join_h = {
            let mut st = shared.lock().unwrap();
            reconcile_worker(&mut st)
        };
        assert!(join_h.is_some());
        if let Some(h) = join_h { h.join().expect("worker must exit without deadlock"); }
        assert!(t0.elapsed() < Duration::from_millis(500), "stop took too long: {:?}", t0.elapsed());
    }
}
