//! Multi-window `HWND_BOTTOM` host lifecycle, dirty-only tick dispatch, and public API for `editor-m3`.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::{HashMap, HashSet}, ptr};
use winrust_common::luna::{Profile, WidgetInstance, WidgetKind, grid::EditOverlay, layout, presets};
use windows_sys::Win32::{
    Foundation::{HWND, SYSTEMTIME},
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::WindowsAndMessaging::*,
};

use super::{
    super::data::{calendar, photo_cache, sysmon, weather},
    host_wnd::{foreground_covers, paint_widget, primary_monitor, register_class},
    state::STATE,
};

pub(super) const CLASS_NAME: &str = "RxLunaWidget";
pub(super) const HOST_TIMER_ID: usize = 7;
pub(super) const HWND_BOTTOM: HWND = 1 as HWND;
const TICK_MS: u32 = 1_000;
const FS_POLL_MS: u32 = 1_500;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) enum EditEvent {
    MouseDown { id: String, screen_pt: [i32; 2], local_pt: [i32; 2] },
    MouseMove { id: String, screen_pt: [i32; 2], local_pt: [i32; 2] },
    MouseUp { id: String, screen_pt: [i32; 2], local_pt: [i32; 2] },
    RightClick { id: String, screen_pt: [i32; 2] },
    KeyDown { id: String, vk: u32, ctrl: bool, shift: bool },
}

pub(crate) type EditHandler = fn(EditEvent);

pub(super) struct WidgetWin {
    pub hwnd: HWND,
    pub inst: WidgetInstance,
    pub rect: [i32; 4],
    pub dpi: u32,
}

pub(super) struct HostState {
    pub desktop_hwnd: HWND,
    pub profile: Option<Profile>,
    pub edit: Option<EditOverlay>,
    pub edit_handler: Option<EditHandler>,
    pub weather_setup: Option<fn(HWND)>,
    pub timer_done: Option<fn(&str, u64)>,
    pub mon: [i32; 4],
    pub dpi: u32,
    pub hidden_for_fs: bool,
    pub last_minute: Option<(i32, u8, u8, u16, u16)>,
    pub wins: HashMap<String, WidgetWin>,
}

thread_local! {
    pub(super) static HOST: RefCell<HostState> = RefCell::new(HostState {
        desktop_hwnd: ptr::null_mut(), profile: None, edit: None, edit_handler: None, weather_setup: None, timer_done: None,
        mon: [0, 0, 1920, 1080], dpi: 96, hidden_for_fs: false, last_minute: None, wins: HashMap::new(),
    });
}

pub(super) unsafe fn on_tick() {
    let (mon, was_hidden, timer_hwnd) = HOST.with_borrow(|h| (h.mon, h.hidden_for_fs, h.wins.values().next().map(|w| w.hwnd)));
    if foreground_covers(mon) {
        if !was_hidden {
            HOST.with_borrow_mut(|h| h.hidden_for_fs = true);
            let hwnds: Vec<HWND> = HOST.with_borrow(|h| h.wins.values().map(|w| w.hwnd).collect());
            for hwnd in hwnds { ShowWindow(hwnd, SW_HIDE); }
        }
        if let Some(th) = timer_hwnd { SetTimer(th, HOST_TIMER_ID, FS_POLL_MS, None); }
        return;
    }
    if was_hidden {
        HOST.with_borrow_mut(|h| h.hidden_for_fs = false);
        let ids: Vec<(String, HWND)> = HOST.with_borrow(|h| h.wins.iter().map(|(k, w)| (k.clone(), w.hwnd)).collect());
        for (id, hwnd) in ids { ShowWindow(hwnd, SW_SHOWNOACTIVATE); paint_widget(&id); }
        if let Some(th) = timer_hwnd { SetTimer(th, HOST_TIMER_ID, TICK_MS, None); }
    }

    let due_notes = STATE.with_borrow_mut(|s| s.flush_due_notes(None));
    for content_id in due_notes {
        repaint_where(|w| w.kind == WidgetKind::Notes && w.content_id == content_id);
    }
    let fired = STATE.with_borrow_mut(|s| s.check_due_timers(weather::now_utc_ms()));
    if let Some(cb) = HOST.with_borrow(|h| h.timer_done) { for (id, run_id) in &fired { cb(id, *run_id); } }
    if sysmon::tick(false) { repaint_where(|w| w.kind == WidgetKind::CpuMemory); }
    for key in photo_cache::poll_ready() {
        repaint_where(|w| w.kind == WidgetKind::Photo && w.asset_id == key.asset_id);
    }
    if weather::poll_and_refresh(false) { repaint_where(|w| w.kind == WidgetKind::Forecast); }

    let st = calendar::today_ymd();
    let mut tm = SYSTEMTIME::default();
    GetLocalTime(&mut tm);
    let key = (st.0, st.1, st.2, tm.wHour, tm.wMinute);
    let min_changed = HOST.with_borrow_mut(|h| { let c = h.last_minute != Some(key); if c { h.last_minute = Some(key); } c });
    let day_changed = STATE.with_borrow_mut(|s| s.sync_today());
    if min_changed || day_changed {
        repaint_where(|w| matches!(w.kind, WidgetKind::Clock | WidgetKind::AnalogClock | WidgetKind::Month));
    }
    let running: Vec<String> = STATE.with_borrow(|s| s.timers.iter().filter(|(_, t)| t.running).map(|(k, _)| k.clone()).collect());
    if !running.is_empty() || !fired.is_empty() {
        repaint_where(|w| w.kind == WidgetKind::Timer && (running.contains(&w.content_id) || fired.iter().any(|(fid, _)| fid == &w.content_id)));
    }
}

unsafe fn repaint_where(pred: impl Fn(&WidgetInstance) -> bool) {
    let ids: Vec<String> = HOST.with_borrow(|h| h.wins.iter().filter(|(_, w)| pred(&w.inst)).map(|(k, _)| k.clone()).collect());
    for id in ids { paint_widget(&id); }
}

pub(crate) fn sync(desktop_hwnd: HWND, profile: &Profile, edit: Option<&EditOverlay>) {
    if !profile.enabled || desktop_hwnd.is_null() { on_destroy(); return; }
    let (mon, dpi) = primary_monitor();
    let mw_dip = ((mon[2] - mon[0]) as i64 * 96 / dpi.max(96) as i64) as i32;
    let mh_dip = ((mon[3] - mon[1]) as i64 * 96 / dpi.max(96) as i64) as i32;
    let compact = layout::grid_spec(mw_dip, mh_dip).compact;
    let page = edit.map(|e| e.active_page).unwrap_or_else(|| STATE.with_borrow(|s| s.active_page));
    STATE.with_borrow_mut(|s| { s.compact = compact; s.active_page = page; });
    let projected = if compact { presets::compact_layout(&profile.widgets, page) } else { profile.widgets.clone() };
    let visible: Vec<WidgetInstance> = projected.into_iter().filter(|w| w.visible).collect();
    let cpu_count = visible.iter().filter(|w| w.kind == WidgetKind::CpuMemory).count();
    sysmon::set_visible_count(cpu_count);
    if cpu_count > 0 { sysmon::tick(true); }

    unsafe {
        register_class();
        let covered = foreground_covers(mon);
        let prev_edit = HOST.with_borrow_mut(|h| {
            let pe = h.edit.clone();
            h.desktop_hwnd = desktop_hwnd; h.profile = Some(profile.clone()); h.edit = edit.cloned();
            h.mon = mon; h.dpi = dpi; h.hidden_for_fs = covered;
            pe
        });
        let keep_ids: HashSet<String> = visible.iter().map(|w| w.id.clone()).collect();
        let remove: Vec<WidgetWin> = HOST.with_borrow_mut(|h| {
            let gone: Vec<String> = h.wins.keys().filter(|k| !keep_ids.contains(*k)).cloned().collect();
            gone.into_iter().filter_map(|k| h.wins.remove(&k)).collect()
        });
        for old in remove {
            if !old.hwnd.is_null() && IsWindow(old.hwnd) != 0 { KillTimer(old.hwnd, HOST_TIMER_ID); DestroyWindow(old.hwnd); }
        }
        let mut dirty_ids = Vec::new();
        for inst in visible {
            let r = layout::widget_rect_px(mon, dpi, &inst);
            let (rw, rh) = ((r[2] - r[0]).max(1), (r[3] - r[1]).max(1));
            let existing = HOST.with_borrow_mut(|h| {
                let win = h.wins.get_mut(&inst.id)?;
                let changed = win.inst != inst || win.rect != r || win.dpi != dpi || prev_edit.as_ref() != edit;
                win.inst = inst.clone(); win.rect = r; win.dpi = dpi;
                Some((win.hwnd, changed))
            });
            if let Some((hwnd, changed)) = existing {
                if changed {
                    SetWindowPos(hwnd, HWND_BOTTOM, r[0], r[1], rw, rh, SWP_NOACTIVATE | if covered { 0 } else { SWP_SHOWWINDOW });
                    dirty_ids.push(inst.id);
                }
            } else {
                let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, crate::w(CLASS_NAME).as_ptr(), ptr::null(), WS_POPUP, r[0], r[1], rw, rh, desktop_hwnd, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
                if !hwnd.is_null() {
                    HOST.with_borrow_mut(|h| { h.wins.insert(inst.id.clone(), WidgetWin { hwnd, inst: inst.clone(), rect: r, dpi }); });
                    if !covered { SetWindowPos(hwnd, HWND_BOTTOM, r[0], r[1], rw, rh, SWP_NOACTIVATE | SWP_SHOWWINDOW); }
                    dirty_ids.push(inst.id);
                }
            }
        }
        for id in dirty_ids { paint_widget(&id); }
        if let Some(th) = HOST.with_borrow(|h| h.wins.values().next().map(|w| w.hwnd)) {
            SetTimer(th, HOST_TIMER_ID, if covered { FS_POLL_MS } else { TICK_MS }, None);
        }
    }
}

pub(crate) fn reposition(desktop_hwnd: HWND) {
    let snap = HOST.with_borrow(|h| h.profile.clone().map(|p| (p, h.edit.clone())));
    if let Some((prof, ed)) = snap { sync(desktop_hwnd, &prof, ed.as_ref()); }
}

pub(crate) fn invalidate_id(id: &str) { unsafe { paint_widget(id); } }

pub(crate) fn on_destroy() {
    sysmon::set_visible_count(0);
    let wins: Vec<WidgetWin> = HOST.with_borrow_mut(|h| h.wins.drain().map(|(_, v)| v).collect());
    unsafe {
        for w in wins {
            if !w.hwnd.is_null() && IsWindow(w.hwnd) != 0 { KillTimer(w.hwnd, HOST_TIMER_ID); DestroyWindow(w.hwnd); }
        }
    }
    STATE.with_borrow_mut(|s| { s.flush_due_notes(None); s.hits.clear(); });
}

pub(crate) fn set_edit_handler(handler: Option<EditHandler>) { HOST.with_borrow_mut(|h| h.edit_handler = handler); }
pub(crate) fn set_weather_setup_handler(handler: Option<fn(HWND)>) { HOST.with_borrow_mut(|h| h.weather_setup = handler); }
#[allow(dead_code)]
pub(crate) fn set_timer_done_handler(handler: Option<fn(&str, u64)>) { HOST.with_borrow_mut(|h| h.timer_done = handler); }
#[allow(dead_code)]
pub(crate) fn widget_rect_for(id: &str) -> Option<[i32; 4]> { HOST.with_borrow(|h| h.wins.get(id).map(|w| w.rect)) }
#[allow(dead_code)]
pub(crate) fn hit_widget_at(screen_pt: [i32; 2]) -> Option<String> {
    HOST.with_borrow(|h| h.wins.iter().find(|(_, w)| screen_pt[0] >= w.rect[0] && screen_pt[0] < w.rect[2] && screen_pt[1] >= w.rect[1] && screen_pt[1] < w.rect[3]).map(|(k, _)| k.clone()))
}
#[allow(dead_code)]
pub(crate) fn active_page() -> u8 { STATE.with_borrow(|s| s.active_page) }
pub(crate) fn set_active_page(page: u8) { STATE.with_borrow_mut(|s| s.active_page = page % 2); }
#[allow(dead_code)]
pub(crate) fn is_compact() -> bool { STATE.with_borrow(|s| s.compact) }
pub(crate) fn reload_weather() { weather::reload_from_disk(); let _ = weather::poll_and_refresh(true); unsafe { repaint_where(|w| w.kind == WidgetKind::Forecast); } }
pub(crate) fn refresh_photos() { photo_cache::reset(); unsafe { repaint_where(|w| w.kind == WidgetKind::Photo); } }
