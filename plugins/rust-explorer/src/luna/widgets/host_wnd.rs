//! Per-widget window painting, hit dispatch, fullscreen check, and `RxLunaWidget` wndproc.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::{WidgetKind, tokens}, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{BeginPaint, ClientToScreen, DT_CENTER, DT_SINGLELINE, DT_VCENTER, EndPaint, GetMonitorInfoW, HDC, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT},
        WindowsAndMessaging::*,
    },
};

use super::{
    super::data::{calendar, sysmon, weather},
    host::{CLASS_NAME, EditEvent, HOST, HOST_TIMER_ID, HWND_BOTTOM, invalidate_id, on_tick, set_active_page, sync},
    host_notes, render_a, render_b,
    state::{HitAction, HitRegion, STATE, pt_in_rect},
    surface::{Canvas, Palette},
};

const FS_TOLERANCE_PX: i32 = 2;
const EXCLUDED_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_luna_status", "RxLunaClock", CLASS_NAME];

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_fullscreen_cover(fg_class: &str, fg_rect: [i32; 4], mon: [i32; 4]) -> bool {
    if mon[2] <= mon[0] || mon[3] <= mon[1] || fg_class.is_empty() { return false; }
    if EXCLUDED_CLASSES.iter().any(|c| fg_class.eq_ignore_ascii_case(c)) { return false; }
    fg_rect[0] <= mon[0] + FS_TOLERANCE_PX && fg_rect[1] <= mon[1] + FS_TOLERANCE_PX
        && fg_rect[2] >= mon[2] - FS_TOLERANCE_PX && fg_rect[3] >= mon[3] - FS_TOLERANCE_PX
}

pub(super) unsafe fn foreground_covers(mon: [i32; 4]) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 { return false; }
    let mut cls_buf = [0u16; 128];
    let n = GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    if n <= 0 { return false; }
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r) == 0 { return false; }
    is_fullscreen_cover(&String::from_utf16_lossy(&cls_buf[..n as usize]), [r.left, r.top, r.right, r.bottom], mon)
}

pub(super) fn primary_monitor() -> ([i32; 4], u32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let rect = if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
            [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom]
        } else {
            [0, 0, GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)]
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if !mon.is_null() && GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx != 0 { dx } else { crate::ui::dpi_default().max(96) };
        (rect, dpi)
    }
}

pub(super) unsafe fn register_class() {
    if CLASS_REGISTERED.swap(true, Relaxed) { return; }
    let cls = crate::w(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(widget_proc),
        hInstance: GetModuleHandleW(ptr::null()),
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassExW(&wc);
}

pub(super) unsafe fn paint_widget(id: &str) {
    let ctx = HOST.with_borrow(|h| {
        let win = h.wins.get(id)?;
        let prof = h.profile.as_ref()?;
        Some((win.hwnd, win.inst.clone(), win.rect, win.dpi, prof.profile_id.clone(), h.edit.clone(), h.hidden_for_fs))
    });
    let Some((hwnd, inst, r, dpi, profile_id, edit, hidden)) = ctx else { return; };
    if hidden || hwnd.is_null() || IsWindow(hwnd) == 0 { return; }
    let (w, h_px) = ((r[2] - r[0]).max(1), (r[3] - r[1]).max(1));
    let Some(c) = Canvas::new(w, h_px, dpi) else { return; };
    let pal = Palette::from_profile(&profile_id);
    let compact_sw = STATE.with_borrow(|s| if s.compact { Some(1 - (s.active_page % 2)) } else { None });
    let mut hits = Vec::new();
    let mut note_input: Option<RECT> = None;

    match inst.kind {
        WidgetKind::Photo => {
            render_a::render_photo(&c, &pal, &inst);
            if inst.id == "angel" {
                if let Some(target_page) = compact_sw {
                    let sw = RECT { left: w - c.px(66), top: c.px(12), right: w - c.px(12), bottom: c.px(34) };
                    c.fill_round_rect(sw.left as f32, sw.top as f32, (sw.right - sw.left) as f32, (sw.bottom - sw.top) as f32, c.px(8) as f32, tokens::argb(tokens::CARD_BG, 210));
                    c.draw_text(t!("Заметки", "Notes", tw: "筆記"), sw, c.px(10), 500, pal.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    hits.push(HitRegion { rect: sw, action: HitAction::PageSwitch(target_page) });
                }
            }
        }
        WidgetKind::Notes => {
            let (nh, ir) = STATE.with_borrow_mut(|s| {
                let ns = s.ensure_notes(&inst.content_id);
                render_a::render_notes(&c, &pal, &inst, ns, compact_sw)
            });
            hits = nh;
            note_input = Some(ir);
        }
        WidgetKind::CpuMemory => {
            render_a::render_cpu_memory(&c, &pal);
            let snap = sysmon::snapshot();
            host_notes::set_tooltip(hwnd, &format!("{:.1} / {:.1} GiB", snap.mem_avail_gib, snap.mem_total_gib));
        }
        WidgetKind::Timer => hits = STATE.with_borrow_mut(|s| {
            let t = s.timer_mut(&inst.content_id).clone();
            render_a::render_timer(&c, &pal, &inst, &t)
        }),
        WidgetKind::Month => hits = STATE.with_borrow(|s| render_b::render_month(&c, &pal, &inst, &s.calendar)),
        WidgetKind::Forecast => hits = render_b::render_forecast(&c, &pal, &inst),
        WidgetKind::Clock => render_b::render_clock(&c, &pal),
        WidgetKind::AnalogClock => render_b::render_analog_clock(&c, &pal),
        WidgetKind::Lyrics | WidgetKind::NowPlaying | WidgetKind::RecordPlayer => render_b::render_media_idle(&c, &pal, &inst),
    }

    if let Some(ov) = edit.as_ref() {
        let sel = ov.selected_id.as_deref() == Some(id);
        c.draw_edit_overlay(&pal, sel, sel && ov.forbidden);
    }
    c.commit(hwnd);
    STATE.with_borrow_mut(|s| { s.hits.insert(id.to_string(), hits); });
    if let Some(ir) = note_input {
        host_notes::sync_note_edit(hwnd, id, &inst.content_id, ir, dpi, edit.is_none());
    }
}

pub(super) fn on_note_quick_add(widget_id: &str, content_id: &str, text: String) {
    if STATE.with_borrow_mut(|s| s.add_note(content_id, text)) { invalidate_id(widget_id); }
}

unsafe fn handle_hit(hwnd: HWND, id: &str, action: HitAction) {
    let cid = HOST.with_borrow(|h| h.wins.get(id).map(|w| w.inst.content_id.clone()).unwrap_or_default());
    match action {
        HitAction::NoteToggle(item_id) => { STATE.with_borrow_mut(|s| s.toggle_note(&cid, item_id)); paint_widget(id); }
        HitAction::NoteRetry => { STATE.with_borrow_mut(|s| { s.flush_due_notes(Some(if cid.is_empty() { "notes-main" } else { &cid })); }); paint_widget(id); }
        HitAction::NoteFocusInput => host_notes::focus_note_edit(hwnd),
        HitAction::TimerToggle => { STATE.with_borrow_mut(|s| s.timer_toggle(&cid)); paint_widget(id); }
        HitAction::TimerReset => { STATE.with_borrow_mut(|s| s.timer_reset(&cid)); paint_widget(id); }
        HitAction::TimerRepeat => { STATE.with_borrow_mut(|s| s.timer_repeat(&cid)); paint_widget(id); }
        HitAction::TimerPreset(secs) => { STATE.with_borrow_mut(|s| s.timer_set_preset(&cid, secs)); paint_widget(id); }
        HitAction::CalPrev => { STATE.with_borrow_mut(|s| { s.calendar.viewed = calendar::step_month(s.calendar.viewed.0, s.calendar.viewed.1, -1); }); paint_widget(id); }
        HitAction::CalNext => { STATE.with_borrow_mut(|s| { s.calendar.viewed = calendar::step_month(s.calendar.viewed.0, s.calendar.viewed.1, 1); }); paint_widget(id); }
        HitAction::CalHome => { STATE.with_borrow_mut(|s| { let t = s.calendar.last_today; s.calendar.viewed = (t.0, t.1); }); paint_widget(id); }
        HitAction::WeatherSetup => { if let Some(cb) = HOST.with_borrow(|h| h.weather_setup) { cb(hwnd); } }
        HitAction::WeatherRetry => { let _ = weather::poll_and_refresh(true); paint_widget(id); }
        HitAction::PageSwitch(page) => {
            set_active_page(page);
            let snapshot = HOST.with_borrow(|h| h.profile.clone().map(|p| (h.desktop_hwnd, p, h.edit.clone())));
            if let Some((desk, prof, ed)) = snapshot { sync(desk, &prof, ed.as_ref()); }
        }
    }
}

unsafe fn find_id_by_hwnd(hwnd: HWND) -> Option<String> {
    HOST.with_borrow(|h| h.wins.iter().find(|(_, w)| w.hwnd == hwnd).map(|(k, _)| k.clone()))
}

unsafe extern "system" fn widget_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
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
        WM_CTLCOLOREDIT => host_notes::handle_ctlcolor_edit(wp as HDC, lp as HWND).map_or_else(|| DefWindowProcW(h, msg, wp, lp), |br| br as LRESULT),
        WM_TIMER if wp == HOST_TIMER_ID => { on_tick(); 0 }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            if let Some(id) = find_id_by_hwnd(h) { paint_widget(&id); }
            0
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
            let (lx, ly) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut pt = POINT { x: lx, y: ly };
            ClientToScreen(h, &mut pt);
            let Some(id) = find_id_by_hwnd(h) else { return 0; };
            if let Some(cb) = HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler)) {
                let ev = match msg {
                    WM_LBUTTONDOWN => EditEvent::MouseDown { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] },
                    WM_MOUSEMOVE => EditEvent::MouseMove { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] },
                    _ => EditEvent::MouseUp { id, screen_pt: [pt.x, pt.y], local_pt: [lx, ly] },
                };
                cb(ev);
                return 0;
            }
            if msg == WM_LBUTTONDOWN {
                let action = STATE.with_borrow(|s| s.hits.get(&id).and_then(|list| list.iter().find(|r| pt_in_rect(r.rect, lx, ly)).map(|r| r.action.clone())));
                if let Some(act) = action { handle_hit(h, &id, act); }
            }
            0
        }
        WM_RBUTTONUP => {
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ClientToScreen(h, &mut pt);
            if let (Some(id), Some(cb)) = (find_id_by_hwnd(h), HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler))) {
                cb(EditEvent::RightClick { id, screen_pt: [pt.x, pt.y] });
            }
            0
        }
        WM_KEYDOWN => {
            if let (Some(id), Some(cb)) = (find_id_by_hwnd(h), HOST.with_borrow(|st| st.edit.as_ref().and(st.edit_handler))) {
                cb(EditEvent::KeyDown { id, vk: wp as u32, ctrl: GetKeyState(VK_CONTROL as i32) < 0, shift: GetKeyState(VK_SHIFT as i32) < 0 });
                return 0;
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_NCDESTROY => { host_notes::destroy_for_parent(h); 0 }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
