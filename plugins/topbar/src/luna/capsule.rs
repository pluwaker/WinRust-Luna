//! topbar: Luna M2 interactive top-right status capsule (`topbar_luna_status`).
//! Layered per-pixel alpha pill with hover highlights, slot clicks, volume wheel/mute, battery, notifications, and clock.

use super::capsule_draw::{self, DrawData};
use super::hit::{self, CapsuleLayout, Slot};
use super::*;

const CLASS: &str = "topbar_luna_status";

#[derive(Clone, PartialEq, Eq)]
struct SnapKey {
    mon: [i32; 4], dpi: u32, top_gap_dip: u8, net: u8, vol_pct: i32, muted: bool, bat_pct: i32, bat_ac: bool, lang: String, unread: usize, quiet: bool, time: String,
}

struct CapsuleState {
    hwnd: HWND, registered: bool, visible: bool, tracking: bool, buf: FrameBuf, font_dpi: u32,
    f_text: HFONT, f_icon: HFONT, rect: [i32; 4], hover: Option<Slot>, last: Option<SnapKey>, last_layout: Option<CapsuleLayout>,
}

impl CapsuleState {
    const fn new() -> Self {
        Self { hwnd: null_mut(), registered: false, visible: false, tracking: false, buf: FrameBuf::EMPTY, font_dpi: 0, f_text: null_mut(), f_icon: null_mut(), rect: [0; 4], hover: None, last: None, last_layout: None }
    }
    unsafe fn drop_fonts(&mut self) {
        if !self.f_text.is_null() { DeleteObject(self.f_text); self.f_text = null_mut(); }
        if !self.f_icon.is_null() { DeleteObject(self.f_icon); self.f_icon = null_mut(); }
        self.font_dpi = 0;
    }
}

thread_local! {
    static STATE: RefCell<CapsuleState> = const { RefCell::new(CapsuleState::new()) };
}

fn net_code() -> u8 {
    match status::net() { Link::Wifi(_) => 1, Link::NoInternet(_) => 2, Link::Cable => 3, Link::Offline => 4 }
}

fn notif_unread() -> usize {
    crate::notif::LIST.try_lock().ok().and_then(|g| g.as_ref().map(Vec::len)).unwrap_or(0)
}

fn hit_at(x: i32, y: i32) -> Option<(Slot, [i32; 4], u32, [i32; 4])> {
    STATE.with_borrow(|s| {
        let (snap, lay) = (s.last.as_ref()?, s.last_layout.as_ref()?);
        let [l, t, r, b] = s.rect;
        let (w, h) = ((r - l).max(0), (b - t).max(0));
        let slot = lay.hit_px(x, y, snap.dpi, w, h)?;
        let sp = lay.slot_px(slot, snap.dpi, w, h)?;
        Some((slot, s.rect, snap.dpi, sp))
    })
}

unsafe fn long_date() -> String {
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let mut buf = [0u16; 96];
    let n = GetDateFormatW(0x0400, 2, &t, null(), buf.as_mut_ptr(), buf.len() as i32); // DATE_LONGDATE
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() }
}

unsafe fn set_hover(hwnd: HWND, next: Option<Slot>) {
    let info = STATE.with_borrow_mut(|s| {
        if s.hover == next { return None; }
        s.hover = next;
        let snap = s.last.clone()?;
        let sp = next.and_then(|sl| s.last_layout.as_ref()?.slot_px(sl, snap.dpi, (s.rect[2] - s.rect[0]).max(0), (s.rect[3] - s.rect[1]).max(0)));
        Some((snap, s.rect, sp))
    });
    let Some((snap, cap_rect, sp)) = info else { return };
    render(hwnd, &snap, next);
    let bar = BAR.load(Relaxed) as HWND;
    if next == Some(Slot::Clock) {
        if let Some([sl, _, sr, _]) = sp {
            let date = long_date();
            if !date.is_empty() {
                let anchor = tray::hover::Anchor::below(RECT { left: cap_rect[0] + sl, top: cap_rect[1], right: cap_rect[0] + sr, bottom: cap_rect[3] }, layout::dip_to_px(6, snap.dpi));
                show_tip_at(date, cap_rect[0] + (sl + sr) / 2, false, Some(anchor));
            }
        }
    } else {
        hide_tip(bar);
    }
}

unsafe extern "system" fn capsule_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            if STATE.with_borrow(|s| !s.tracking) {
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                if TrackMouseEvent(&mut tme) != 0 { STATE.with_borrow_mut(|s| s.tracking = true); }
            }
            let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
            set_hover(hwnd, hit_at(x, y).map(|h| h.0));
            return 0;
        }
        WM_MOUSELEAVE => {
            STATE.with_borrow_mut(|s| s.tracking = false);
            set_hover(hwnd, None);
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let (x, y) = ((lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
            let Some((slot, cap_rect, _, _)) = hit_at(x, y) else { return 0; };
            hide_tip(BAR.load(Relaxed) as HWND);
            match (msg, slot) {
                (WM_LBUTTONDOWN, Slot::Net) => fly::toggle_below(fly::Kind::Wifi, cap_rect),
                (WM_RBUTTONDOWN, Slot::Net) => fly::toggle_below(fly::Kind::Quick, cap_rect),
                (WM_LBUTTONDOWN, Slot::Vol) => fly::toggle_below(fly::Kind::Volume, cap_rect),
                (WM_MBUTTONDOWN, Slot::Vol) => { toggle_mute(); refresh(); }
                (WM_LBUTTONDOWN, Slot::Bat) => fly::toggle_below(fly::Kind::Quick, cap_rect),
                (WM_LBUTTONDOWN, Slot::Lang) => next_lang(BAR.load(Relaxed) as HWND, false),
                (WM_LBUTTONDOWN, Slot::Notif | Slot::Clock) => fly::toggle_below(fly::Kind::Cal, cap_rect),
                _ => {}
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let mut pt = POINT { x: (lp & 0xffff) as i16 as i32, y: ((lp >> 16) & 0xffff) as i16 as i32 };
            ScreenToClient(hwnd, &mut pt);
            if hit_at(pt.x, pt.y).is_some_and(|h| h.0 == Slot::Vol) {
                let steps = bar_input::wheel_notches(VOL_I, wp);
                if steps != 0 { add_volume(2 * steps); refresh(); }
            }
            return 0;
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            super::refresh();
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn read_snap() -> SnapKey {
    let (vol_pct, muted) = VOL.get();
    let (bat_pct, bat_ac) = BAT.get();
    let raw = LANG_LABEL.with_borrow(|s| s.trim().to_string());
    let lang = if raw.is_empty() || raw == "—" { "EN".into() } else { raw };
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    SnapKey {
        mon: barmon::rect(), dpi: super::dpi(), top_gap_dip: media_source::top_gap_dip(), net: net_code(), vol_pct, muted, bat_pct, bat_ac, lang,
        unread: notif_unread(), quiet: quiet::on(), time: format!("{:02}:{:02}", t.wHour, t.wMinute),
    }
}

unsafe fn ensure_fonts(s: &mut CapsuleState, dpi: u32) {
    if !s.f_text.is_null() && !s.f_icon.is_null() && s.font_dpi == dpi { return; }
    s.drop_fonts();
    let (face, gface) = (wide(winrust_common::style::sans_face()), wide(winrust_common::style::icon_face()));
    s.f_text = CreateFontW(-layout::dip_to_px(13, dpi).max(1), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    s.f_icon = CreateFontW(-layout::dip_to_px(14, dpi).max(1), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, gface.as_ptr());
    s.font_dpi = dpi;
}

unsafe fn ensure_window() -> HWND {
    STATE.with_borrow_mut(|s| {
        if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 { return s.hwnd; }
        let (hi, cls) = (GetModuleHandleW(null()), wide(CLASS));
        if !s.registered {
            let wc = WNDCLASSW { lpfnWndProc: Some(capsule_proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: cls.as_ptr(), ..zeroed() };
            RegisterClassW(&wc);
            s.registered = true;
        }
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        s.hwnd = CreateWindowExW(ex, cls.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null());
        s.visible = false; s.tracking = false; s.hover = None; s.last = None; s.last_layout = None;
        s.hwnd
    })
}

unsafe fn render(hwnd: HWND, snap: &SnapKey, hover: Option<Slot>) {
    let vol_text = hit::vol_label(snap.vol_pct, snap.muted);
    let lay = CapsuleLayout::compute(&vol_text, &snap.lang, snap.bat_pct);
    let mut rect = layout::status_capsule_rect(snap.mon, snap.dpi, lay.width_dip);
    let y_off = layout::dip_to_px(snap.top_gap_dip as i32, snap.dpi);
    rect[1] += y_off;
    rect[3] += y_off;
    let (w, h) = ((rect[2] - rect[0]).max(2), (rect[3] - rect[1]).max(2));
    let screen = GetDC(null_mut());
    if screen.is_null() { return; }
    let (dc, bits, f_text, f_icon) = STATE.with_borrow_mut(|s| {
        ensure_fonts(s, snap.dpi);
        let slot = Cell::new(s.buf);
        let (dc, bits) = paint::frame_buffer(&slot, screen, w, h, true);
        s.buf = slot.get();
        (dc, bits, s.f_text, s.f_icon)
    });
    if dc.is_null() || bits.is_null() { ReleaseDC(null_mut(), screen); return; }
    let data = DrawData { hwnd, dpi: snap.dpi, top_gap_dip: snap.top_gap_dip, screen_pos: (rect[0], rect[1]), net: snap.net, vol_pct: snap.vol_pct, muted: snap.muted, bat_pct: snap.bat_pct, bat_ac: snap.bat_ac, lang: &snap.lang, unread: snap.unread, quiet: snap.quiet, time: &snap.time, vol_text: &vol_text };
    capsule_draw::paint_frame(dc, bits, w, h, &data, &lay, hover, f_text, f_icon);

    let (dst, size, src) = (POINT { x: rect[0], y: rect[1] }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(hwnd, screen, &dst, &size, dc, &src, 0, &blend, ULW_ALPHA);
    ReleaseDC(null_mut(), screen);
    SetWindowPos(hwnd, HWND_TOPMOST, rect[0], rect[1], w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
    STATE.with_borrow_mut(|s| { s.visible = true; s.rect = rect; s.hover = hover; s.last = Some(snap.clone()); s.last_layout = Some(lay); });
}

pub(super) unsafe fn sync(active: bool, hidden: bool) {
    if !active { destroy(); return; }
    let hwnd = ensure_window();
    if hwnd.is_null() { return; }
    if hidden {
        ShowWindow(hwnd, SW_HIDE);
        STATE.with_borrow_mut(|s| { s.visible = false; s.hover = None; s.tracking = false; });
        return;
    }
    let (snap, hover) = (read_snap(), STATE.with_borrow(|s| s.hover));
    render(hwnd, &snap, hover);
}

pub(super) unsafe fn sync_visibility(active: bool, hidden: bool) {
    if !active { destroy(); return; }
    if hidden {
        hide_tip(BAR.load(Relaxed) as HWND);
        STATE.with_borrow_mut(|s| {
            if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 && s.visible { ShowWindow(s.hwnd, SW_HIDE); }
            s.visible = false; s.hover = None; s.tracking = false;
        });
    } else { sync(true, false); }
}

pub(super) unsafe fn refresh() {
    let hwnd = ensure_window();
    if hwnd.is_null() { return; }
    let snap = read_snap();
    let redraw = STATE.with_borrow(|s| (!s.visible || s.last.as_ref() != Some(&snap)).then_some(s.hover));
    if let Some(hover) = redraw { render(hwnd, &snap, hover); }
}

pub(super) unsafe fn point_in_window(pt: POINT) -> bool {
    let (hw, vis) = STATE.with_borrow(|s| (s.hwnd, s.visible));
    if !vis || hw.is_null() || IsWindowVisible(hw) == 0 { return false; }
    let ctx = windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(-4isize as _);
    let mut r: RECT = zeroed();
    let ok = GetWindowRect(hw, &mut r) != 0;
    windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(ctx);
    ok && pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

pub(super) unsafe fn destroy() {
    STATE.with_borrow_mut(|s| {
        if !s.hwnd.is_null() && IsWindow(s.hwnd) != 0 { DestroyWindow(s.hwnd); }
        s.hwnd = null_mut(); s.visible = false; s.tracking = false; s.rect = [0; 4]; s.hover = None; s.last = None; s.last_layout = None;
        s.buf.release(); s.buf = FrameBuf::EMPTY; s.drop_fonts();
    });
}

/// Pure foreground check: `Some(true)` hides the top-right capsule over a maximized/fullscreen app window on the same monitor,
/// `Some(false)` shows it on desktop/windowed/minimized/other monitor, `None` preserves visibility for our own PID.
pub(crate) fn should_hide_for_foreground(fg_class: &str, same_pid: bool, visible: bool, iconic: bool, on_monitor: bool, maximized_or_fullscreen: bool) -> Option<bool> {
    if fg_class.is_empty() || !visible || iconic { return Some(false); }
    if same_pid { return None; }
    let low = fg_class.to_ascii_lowercase();
    let exempt = matches!(
        low.as_str(),
        "progman" | "workerw" | "shell_traywnd" | "shell_secondarytraywnd" | "topbar" | "topbar_luna_status" | "topbar_island" | "winrustfence"
    ) || low.starts_with("rxluna");
    if exempt { return Some(false); }
    Some(on_monitor && maximized_or_fullscreen)
}

fn covers_rect(wr: [i32; 4], target: [i32; 4]) -> bool {
    wr[0] <= target[0] + 2 && wr[1] <= target[1] + 2 && wr[2] >= target[2] - 2 && wr[3] >= target[3] - 2
}

pub(super) unsafe fn app_window_active(mon: [i32; 4], was_hidden: bool) -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() { return false; }
    let (visible, iconic) = (IsWindowVisible(fg) != 0, IsIconic(fg) != 0);
    let mut pid = 0u32;
    GetWindowThreadProcessId(fg, &mut pid);
    let mut cbuf = [0u16; 128];
    let n = GetClassNameW(fg, cbuf.as_mut_ptr(), cbuf.len() as i32);
    let cls = if n > 0 { String::from_utf16_lossy(&cbuf[..n as usize]) } else { String::new() };
    let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let on_mon = !hm.is_null() && GetMonitorInfoW(hm, &mut mi) != 0
        && [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom] == mon;
    let mut wr: RECT = zeroed();
    let has_wr = GetWindowRect(fg, &mut wr) != 0;
    let wr_arr = [wr.left, wr.top, wr.right, wr.bottom];
    let work_arr = [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom];
    let max_or_fs = IsZoomed(fg) != 0 || (has_wr && (covers_rect(wr_arr, mon) || covers_rect(wr_arr, work_arr)));
    should_hide_for_foreground(&cls, pid == std::process::id(), visible, iconic, on_mon, max_or_fs).unwrap_or(was_hidden)
}

#[cfg(test)]
mod tests {
    use super::should_hide_for_foreground;

    #[test]
    fn capsule_visibility_follows_foreground_window() {
        assert_eq!(should_hide_for_foreground("", false, true, false, true, true), Some(false));
        assert_eq!(should_hide_for_foreground("Chrome_WidgetWin_1", false, false, false, true, true), Some(false));
        assert_eq!(should_hide_for_foreground("Chrome_WidgetWin_1", false, true, true, true, true), Some(false));
        assert_eq!(should_hide_for_foreground("topbar_luna_status", true, true, false, true, true), None);
        for cls in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_luna_status", "topbar_island", "WinRustFence", "RxLunaWidget"] {
            assert_eq!(should_hide_for_foreground(cls, false, true, false, true, true), Some(false), "{cls}");
        }
        // Windowed app on same monitor keeps top-right capsule visible.
        assert_eq!(should_hide_for_foreground("Chrome_WidgetWin_1", false, true, false, true, false), Some(false));
        // Maximized or fullscreen app on same monitor hides it.
        assert_eq!(should_hide_for_foreground("Chrome_WidgetWin_1", false, true, false, true, true), Some(true));
        // Maximized or fullscreen app on another monitor keeps it visible.
        assert_eq!(should_hide_for_foreground("Chrome_WidgetWin_1", false, true, false, false, true), Some(false));
    }
}
