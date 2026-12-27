//! `RxLunaScene` layered `HWND_BOTTOM` host with zero-overhead audio/timer gating and PNG export (C10).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    cell::RefCell,
    ptr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Instant,
};
use winrust_common::{
    luna::{
        audio_fft::{AudioAnalyzer, AudioSubscription, SILENCE_MS, SpectrumFrame},
        scenes::SceneTarget,
    },
    motion,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::{
    SceneRuntimeConfig, draw::resolve_colors, draw_extra::render_scene_frame, frame_interval_ms,
    load_runtime_config,
};
use super::super::widgets::{foreground_covers, primary_monitor, surface::Canvas};

const CLASS_NAME: &str = "RxLunaScene";
const SCENE_TIMER_ID: usize = 0x5C3E;
const POLL_MS: u32 = 1_500;
const HWND_BOTTOM: HWND = 1 as HWND;
const EXCLUDED_MAX_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "RxLunaWidget", CLASS_NAME];

struct SceneState {
    hwnd: HWND,
    desktop_hwnd: HWND,
    mon: [i32; 4],
    dpi: u32,
    cfg: SceneRuntimeConfig,
    profile_id: String,
    sub: Option<AudioSubscription>,
    last_audio_at: Option<Instant>,
    phase: f32,
    static_drawn: bool,
    hidden: bool,
    timer_ms: u32,
}

thread_local! { static SCENE: RefCell<Option<SceneState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

/// Pure gating policy: returns `true` only when live audio capture + animation timer are justified.
pub(crate) fn should_run_live(
    luna_enabled: bool,
    target: SceneTarget,
    audio_reactive: bool,
    animations_on: bool,
    fullscreen: bool,
    occluded_max: bool,
    silent_over_limit: bool,
) -> bool {
    luna_enabled
        && target == SceneTarget::Background
        && audio_reactive
        && animations_on
        && !fullscreen
        && !occluded_max
        && !silent_over_limit
}

unsafe fn is_occluded_by_maximized(mon: [i32; 4]) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 || IsZoomed(fg) == 0 {
        return false;
    }
    let mut cls = [0u16; 128];
    let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32);
    if n <= 0 { return false; }
    let name = String::from_utf16_lossy(&cls[..n as usize]);
    if EXCLUDED_MAX_CLASSES.iter().any(|c| name.eq_ignore_ascii_case(c)) {
        return false;
    }
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r) == 0 { return false; }
    r.left <= mon[0] + 8 && r.top <= mon[1] + 8 && r.right >= mon[2] - 8 && r.bottom >= mon[3] - 8
}

unsafe fn register_class() {
    if REGISTERED.swap(true, Relaxed) { return; }
    let cls = crate::w(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(scene_proc),
        hInstance: GetModuleHandleW(ptr::null()),
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassExW(&wc);
}

unsafe fn lower_to_bottom(h: HWND) {
    if h.is_null() || IsWindow(h) == 0 { return; }
    let _ = SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

unsafe fn draw_frame(st: &SceneState, frame: &SpectrumFrame, phase: f32) {
    let (w, h) = ((st.mon[2] - st.mon[0]).max(1), (st.mon[3] - st.mon[1]).max(1));
    let Some(c) = Canvas::new(w, h, st.dpi) else { return; };
    let colors = resolve_colors(&st.cfg.base, &st.profile_id, None, st.cfg.sensitivity_pct);
    render_scene_frame(&c, st.cfg.base.scene_id, &st.cfg, frame, phase, &colors, None);
    c.commit(st.hwnd);
}

unsafe fn step_scene() {
    let now = Instant::now();
    let (hwnd, want_timer, draw_payload) = SCENE.with_borrow_mut(|slot| {
        let Some(st) = slot.as_mut() else { return (ptr::null_mut(), None, None); };
        if st.hwnd.is_null() || IsWindow(st.hwnd) == 0 { return (ptr::null_mut(), None, None); }
        let want_bg = st.cfg.base.target == SceneTarget::Background;
        let fs = foreground_covers(st.mon);
        let occ = is_occluded_by_maximized(st.mon);
        let anim = motion::enabled();
        let can_capture = want_bg && st.cfg.audio_reactive && anim && !fs && !occ;

        if !can_capture {
            st.sub = None;
            if !st.hidden && (fs || occ || !want_bg) {
                ShowWindow(st.hwnd, SW_HIDE);
                st.hidden = true;
            } else if want_bg && !fs && !occ {
                if st.hidden { ShowWindow(st.hwnd, SW_SHOWNOACTIVATE); st.hidden = false; lower_to_bottom(st.hwnd); }
                if !st.static_drawn {
                    st.static_drawn = true;
                    return (st.hwnd, Some(POLL_MS), Some((st.cfg.clone(), st.profile_id.clone(), st.mon, st.dpi, SpectrumFrame::default(), 0.0)));
                }
            }
            return (st.hwnd, Some(POLL_MS), None);
        }

        if st.hidden {
            ShowWindow(st.hwnd, SW_SHOWNOACTIVATE);
            st.hidden = false;
            lower_to_bottom(st.hwnd);
        }
        if st.sub.is_none() {
            st.sub = Some(AudioAnalyzer::subscribe());
            st.last_audio_at = Some(now);
        }
        let frame = st.sub.as_ref().map_or_else(SpectrumFrame::default, AudioSubscription::snapshot);
        if !frame.is_silent { st.last_audio_at = Some(now); }
        let silent_long = st.last_audio_at.is_some_and(|t| t.elapsed().as_millis() as f32 >= SILENCE_MS);
        let live = should_run_live(true, st.cfg.base.target, st.cfg.audio_reactive, anim, fs, occ, silent_long);
        if !live {
            if !st.static_drawn {
                st.static_drawn = true;
                return (st.hwnd, Some(POLL_MS), Some((st.cfg.clone(), st.profile_id.clone(), st.mon, st.dpi, SpectrumFrame::default(), 0.0)));
            }
            return (st.hwnd, Some(POLL_MS), None);
        }
        st.static_drawn = false;
        let interval = frame_interval_ms(st.cfg.fps_limit);
        st.phase += interval as f32 * 0.0018;
        (st.hwnd, Some(interval), Some((st.cfg.clone(), st.profile_id.clone(), st.mon, st.dpi, frame, st.phase)))
    });

    if let Some((cfg, pid, mon, dpi, frame, phase)) = draw_payload {
        let dummy = SceneState {
            hwnd, desktop_hwnd: ptr::null_mut(), mon, dpi, cfg, profile_id: pid,
            sub: None, last_audio_at: None, phase, static_drawn: false, hidden: false, timer_ms: 0,
        };
        draw_frame(&dummy, &frame, phase);
    }
    if !hwnd.is_null() {
        if let Some(ms) = want_timer {
            let need_set = SCENE.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                (st.timer_ms != ms).then(|| { st.timer_ms = ms; ms })
            });
            if let Some(next_ms) = need_set { SetTimer(hwnd, SCENE_TIMER_ID, next_ms, None); }
        }
    }
}

unsafe extern "system" fn scene_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            if lp != 0 {
                let pos = &mut *(lp as *mut WINDOWPOS);
                if pos.flags & SWP_NOZORDER == 0 { pos.hwndInsertAfter = HWND_BOTTOM; }
                pos.flags |= SWP_NOACTIVATE;
            }
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_TIMER if wp == SCENE_TIMER_ID => { step_scene(); 0 }
        WM_NCDESTROY => {
            SCENE.with_borrow_mut(|slot| if slot.as_ref().is_some_and(|st| st.hwnd == h) { *slot = None; });
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub(crate) fn sync(desktop_hwnd: HWND, profile_id: &str, luna_enabled: bool) {
    let cfg = load_runtime_config();
    if !luna_enabled || desktop_hwnd.is_null() || cfg.base.target != SceneTarget::Background {
        on_destroy();
        return;
    }
    let (mon, dpi) = primary_monitor();
    unsafe {
        register_class();
        let reuse = SCENE.with_borrow_mut(|slot| {
            let st = slot.as_mut()?;
            if st.hwnd.is_null() || IsWindow(st.hwnd) == 0 { return None; }
            st.desktop_hwnd = desktop_hwnd;
            st.profile_id = profile_id.to_string();
            st.cfg = cfg.clone();
            st.mon = mon;
            st.dpi = dpi;
            st.static_drawn = false;
            Some(st.hwnd)
        });
        let hwnd = if let Some(h) = reuse {
            let (w, hh) = ((mon[2] - mon[0]).max(1), (mon[3] - mon[1]).max(1));
            SetWindowPos(h, HWND_BOTTOM, mon[0], mon[1], w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            h
        } else {
            let (w, hh) = ((mon[2] - mon[0]).max(1), (mon[3] - mon[1]).max(1));
            let ex = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
            let h = CreateWindowExW(ex, crate::w(CLASS_NAME).as_ptr(), ptr::null(), WS_POPUP, mon[0], mon[1], w, hh, desktop_hwnd, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
            if h.is_null() { return; }
            SetWindowPos(h, HWND_BOTTOM, mon[0], mon[1], w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SCENE.with_borrow_mut(|slot| {
                *slot = Some(SceneState {
                    hwnd: h, desktop_hwnd, mon, dpi, cfg, profile_id: profile_id.to_string(),
                    sub: None, last_audio_at: None, phase: 0.0, static_drawn: false, hidden: false, timer_ms: 0,
                });
            });
            h
        };
        lower_to_bottom(hwnd);
        step_scene();
    }
}

pub(crate) fn on_scene_reload(desktop_hwnd: HWND, profile_id: &str, luna_enabled: bool) {
    sync(desktop_hwnd, profile_id, luna_enabled);
}

pub(crate) fn reposition(desktop_hwnd: HWND) {
    let info = SCENE.with_borrow(|slot| slot.as_ref().map(|st| st.profile_id.clone()));
    if let Some(pid) = info { sync(desktop_hwnd, &pid, true); }
}

pub(crate) fn on_destroy() {
    if let Some(st) = SCENE.with_borrow_mut(|slot| slot.take()) {
        drop(st.sub);
        if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } {
            unsafe {
                KillTimer(st.hwnd, SCENE_TIMER_ID);
                let _ = DestroyWindow(st.hwnd);
            }
        }
    }
}

pub(super) fn current_scene_meta() -> (SceneRuntimeConfig, String, u32) {
    SCENE.with_borrow(|slot| match slot.as_ref() {
        Some(st) => (st.cfg.clone(), st.profile_id.clone(), st.dpi),
        None => (load_runtime_config(), winrust_common::luna::load().profile_id, 96),
    })
}
