//! Action handlers for Island Pro Home dock, quick-action tiles, and Controls tab.

use super::super::*;
use super::tab_weather_ctrl::{self, CtrlHit, WeatherHit};
use super::PRO;

pub(super) unsafe fn run_dock(i: usize) {
    ST.with_borrow_mut(State::fold);
    match i {
        0 => { windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), null(), null(), SW_SHOWNORMAL); }
        1 => { windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("wt.exe").as_ptr(), null(), null(), SW_SHOWNORMAL); }
        2 => { windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("https://").as_ptr(), null(), null(), SW_SHOWNORMAL); }
        _ => crate::settings::bar_settings(),
    }
}

pub(super) unsafe fn run_action(host: HWND, i: usize) {
    let bar = BAR.load(Relaxed) as HWND;
    match i {
        0 | 1 | 2 | 3 | 4 => {
            let packed = match i { 0 => (17 << 8) | 1, 1 => 16 << 8, 2 => (17 << 8) | 2, 3 => (17 << 8) | 3, _ => (17 << 8) | 4 };
            PENDING_SNIP.store(packed, Relaxed);
            ST.with_borrow_mut(|s| { s.fold(); s.out_until = now() + 500; });
            screens::hide(host);
            SetTimer(host, SNIP_TIMER, 120, None);
        }
        5 => {
            if let Some(txt) = crate::hist::get_text_capped(bar, 100_000) {
                if crate::hist::set_text(bar, &txt) {
                    ST.with_borrow_mut(State::fold);
                    crate::keys(&[VK_CONTROL, b'V' as u16]);
                }
            }
        }
        6 => {
            ST.with_borrow_mut(|s| { s.fold(); s.out_until = now() + 500; });
            screens::hide(host);
            PostMessageW(bar, SNIP, 6, 0);
        }
        _ => {
            ST.with_borrow_mut(State::fold);
            windows_sys::Win32::UI::Shell::ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("cmd.exe").as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
    }
}

pub(super) unsafe fn click_weather(area: RECT, x: i32, y: i32) {
    for (r, h) in tab_weather_ctrl::weather_hits(area) {
        if hit(&r, x, y) {
            PRO.with_borrow_mut(|p| p.weather_weekly = h == WeatherHit::Weekly);
            return;
        }
    }
}

pub(super) unsafe fn click_controls(area: RECT, x: i32, y: i32) {
    for (r, h) in tab_weather_ctrl::ctrl_hits(area) {
        if !hit(&r, x, y) { continue; }
        match h {
            CtrlHit::Wifi => { let next = !crate::quick::wifi_radio().unwrap_or(false); crate::quick::set_wifi(next, || {}); }
            CtrlHit::Bt => { let next = !crate::quick::bluetooth().unwrap_or(false); crate::quick::set(false, next); }
            CtrlHit::DarkTheme => { let _ = crate::quick::toggle_windows_theme(); }
            CtrlHit::Brightness => {
                let pct = (((x - r.left) as f32 / (r.right - r.left).max(1) as f32) * 100.0).round().clamp(0.0, 100.0) as u8;
                PRO.with_borrow_mut(|p| p.brightness = pct as i32);
                crate::shared::spawn(move || { let _ = crate::wmi::set_brightness(pct); });
            }
            CtrlHit::Power(kind) => {
                ST.with_borrow_mut(State::fold);
                match kind {
                    0 => { windows_sys::Win32::System::Shutdown::LockWorkStation(); }
                    1 => { if crate::power::ask_power(1) { let _ = winrust_common::power::Action::Sleep.run(); } }
                    2 => { if crate::power::ask_power(2) { let _ = winrust_common::power::Action::Restart.run(); } }
                    _ => { if crate::power::ask_power(3) { let _ = winrust_common::power::Action::ShutDown.run(); } }
                }
            }
        }
        return;
    }
}
