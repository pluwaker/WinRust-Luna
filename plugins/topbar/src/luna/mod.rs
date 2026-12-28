//! topbar: Luna M1 integration (active state, dual-edge work-area math, and status capsule lifecycle).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use winrust_common::luna::{layout, presets, tokens};

mod capsule;
mod capsule_draw;
pub(crate) mod dock_fx;
pub(crate) mod glass_bar;
mod glass_cache;
mod hit;
mod media_cover;
pub(crate) mod media_pub;
pub(crate) mod media_source;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static ACCENT_RGB: AtomicU32 = AtomicU32::new(tokens::ACCENT);

/// Cached active Luna profile accent (`0xRRGGBB`, supports `"luna05"`, `"aurora"`, `"pulse"`).
pub(crate) fn accent_rgb() -> u32 {
    ACCENT_RGB.load(Relaxed)
}

pub(crate) fn accent_for_profile(profile_id: &str) -> u32 {
    presets::preset_accent(profile_id)
}

/// Whether the Luna desktop mode is currently active in topbar.
pub(crate) fn active() -> bool {
    ACTIVE.load(Relaxed)
}

/// Effective DPI for the main bar monitor (falls back to 96 when scale is unset).
pub(crate) fn dpi() -> u32 {
    dpi_from_scale(display_scale())
}

fn dpi_from_scale(scale: f32) -> u32 {
    let d = (scale * 96.0).round();
    if d.is_finite() && d >= 1.0 { d as u32 } else { 96 }
}

/// Luna dock height (`tokens::DOCK_H`) scaled to physical pixels at the main bar's DPI.
pub(crate) fn dock_height_px() -> i32 {
    layout::dip_to_px(tokens::DOCK_H, dpi())
}

/// Luna dock bottom gap (`media_source::dock_gap_dip()`, default `tokens::DOCK_BOTTOM`) in physical px.
pub(crate) fn dock_gap_px() -> i32 {
    dock_gap_px_for(media_source::dock_gap_dip(), dpi())
}

pub(crate) fn dock_gap_px_for(gap_dip: u8, dpi: u32) -> i32 {
    layout::dip_to_px(i32::from(gap_dip.min(24)), dpi)
}

/// Top work-area strip reserved for Luna's island and status capsule (0 when Luna is off).
pub(crate) fn top_reserve_px() -> i32 {
    top_reserve_for(active(), dpi())
}

pub(crate) fn top_reserve_for(on: bool, dpi: u32) -> i32 {
    if on { layout::dip_to_px(tokens::TOP_RESERVE, dpi) } else { 0 }
}

/// Pure work-area transform applying dual-edge reservation only when Luna is on and the bar sits on the bottom edge.
/// Does not register a second AppBar on the same edge.
pub(crate) fn dual_edge_work(mon: [i32; 4], bottom_bar: bool, own_work: [i32; 4], top_reserve: i32) -> [i32; 4] {
    if !bottom_bar || top_reserve <= 0 {
        return own_work;
    }
    let bottom_strip = (mon[3] - own_work[3]).max(0);
    layout::dual_edge_work_area(mon, top_reserve, bottom_strip)
}

/// Applies Luna's top reserve to `own_work` for the main bar monitor when active on a horizontal bottom bar.
pub(crate) fn work_area(mon: [i32; 4], bottom_bar: bool, own_work: [i32; 4]) -> [i32; 4] {
    dual_edge_work(mon, bottom_bar, own_work, top_reserve_px())
}

/// Reloads `winrust_common::luna` profile state and creates/updates or destroys the top-right status capsule.
pub(crate) unsafe fn reload(hwnd: HWND) {
    glass_bar::invalidate_glass_cache();
    i18n::luna::reload();
    let prof = i18n::luna::load();
    let on = prof.enabled;
    ACTIVE.store(on, Relaxed);
    ACCENT_RGB.store(accent_for_profile(&prof.profile_id), Relaxed);
    if !on {
        HIDDEN.store(false, Relaxed);
        dock_fx::reset();
        fly::close_if_capsule();
        capsule::destroy();
        return;
    }
    if !hwnd.is_null() {
        capsule::sync(true, HIDDEN.load(Relaxed));
    }
}

/// Shows or hides the Luna status capsule for fullscreen or active app windows without hiding Dynamic Island.
pub(crate) unsafe fn sync_visibility(fs: bool) {
    let hide = fs || capsule::app_window_active(barmon::rect(), HIDDEN.load(Relaxed));
    HIDDEN.store(hide, Relaxed);
    if hide {
        fly::close_if_capsule();
    }
    capsule::sync_visibility(active(), hide);
}

/// Whether screen point `pt` (physical PMv2 coordinates) lies inside the visible Luna status capsule.
pub(crate) unsafe fn point_in_capsule(pt: POINT) -> bool {
    active() && !HIDDEN.load(Relaxed) && capsule::point_in_window(pt)
}

/// Refreshes the status capsule if Luna is active and any displayed state (time, layout, volume, net, monitor, DPI) changed.
pub(crate) unsafe fn refresh() {
    if !active() { return; }
    let hide = FULLSCREEN.load(Relaxed) || capsule::app_window_active(barmon::rect(), HIDDEN.load(Relaxed));
    let was = HIDDEN.swap(hide, Relaxed);
    if hide {
        if !was {
            fly::close_if_capsule();
            capsule::sync_visibility(true, true);
        }
        return;
    }
    if was { capsule::sync_visibility(true, false); } else { capsule::refresh(); }
}

/// Handles `WinRustLunaChanged` IPC commands sent by desktop widgets and Settings.
pub(crate) unsafe fn on_ipc(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    use winrust_common::luna as l;
    match wp {
        l::CMD_RELOAD => { media_source::invalidate_prefs(); reload(hwnd); place(hwnd); InvalidateRect(hwnd, null(), 0); island::update(); }
        l::CMD_EDIT_STATE => island::on_edit_state(lp != 0),
        l::CMD_MEDIA_PREV => quick::media(0),
        l::CMD_MEDIA_PLAY_PAUSE => quick::media(1),
        l::CMD_MEDIA_NEXT => quick::media(2),
        l::CMD_MEDIA_SEEK => quick::seek((lp as f32 / 1000.0).clamp(0.0, 1.0)),
        l::CMD_MEDIA_OPEN_SOURCE => quick::open_source(),
        l::CMD_MEDIA_NEXT_OUTPUT => island::next_output(),
        l::CMD_MEDIA_PIN_SOURCE => {
            media_source::on_pin_ipc(lp);
            shared::spawn(quick::read_media);
            island::update();
        }
        l::CMD_TIMER_DONE => island::on_timer_done(),
        _ => {}
    }
}

/// Tears down Luna's top-right status capsule and resets cached state on bar destruction.
pub(crate) unsafe fn on_destroy() {
    ACTIVE.store(false, Relaxed);
    HIDDEN.store(false, Relaxed);
    dock_fx::reset();
    fly::close_if_capsule();
    capsule::destroy();
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_1080: [i32; 4] = [0, 0, 1920, 1080];

    #[test]
    fn dual_edge_work_area_reserves_top_and_bottom_and_rolls_back_when_off() {
        // Off: legacy bottom strip untouched.
        let legacy_own = [0, 0, 1920, 1032];
        assert_eq!(top_reserve_for(false, 96), 0);
        assert_eq!(dual_edge_work(MON_1080, true, legacy_own, top_reserve_for(false, 96)), legacy_own);

        // On at 100% DPI: dock (58 + 14 = 72) at bottom, TOP_RESERVE = 0 at top so maximized apps reach y = 0.
        let luna_bottom = layout::dip_to_px(tokens::DOCK_H, 96) + layout::dip_to_px(tokens::DOCK_BOTTOM, 96);
        let luna_own = [0, 0, 1920, MON_1080[3] - luna_bottom];
        let top_96 = top_reserve_for(true, 96);
        assert_eq!(top_96, 0);
        assert_eq!(dual_edge_work(MON_1080, true, luna_own, top_96), [0, 0, 1920, 1008]);

        // On at 125% DPI (120) and 150% DPI (144).
        let top_120 = top_reserve_for(true, 120);
        assert_eq!(top_120, 0);
        let bot_120 = layout::dip_to_px(tokens::DOCK_H, 120) + layout::dip_to_px(tokens::DOCK_BOTTOM, 120);
        assert_eq!(dual_edge_work(MON_1080, true, [0, 0, 1920, 1080 - bot_120], top_120), [0, 0, 1920, 1080 - bot_120]);

        let top_144 = top_reserve_for(true, 144);
        assert_eq!(top_144, 0);
        let bot_144 = layout::dip_to_px(tokens::DOCK_H, 144) + layout::dip_to_px(tokens::DOCK_BOTTOM, 144);
        assert_eq!(dual_edge_work(MON_1080, true, [0, 0, 1920, 1080 - bot_144], top_144), [0, 0, 1920, 1080 - bot_144]);

        // Toggle back off: top reservation is gone and exact legacy/full rcWork is restored.
        assert_eq!(dual_edge_work(MON_1080, true, legacy_own, top_reserve_for(false, 96)), legacy_own);
        assert_eq!(dual_edge_work(MON_1080, true, MON_1080, top_reserve_for(false, 96)), MON_1080);
    }

    #[test]
    fn non_bottom_bars_and_negative_monitor_origins_behave_safely() {
        let top_own = [0, 48, 1920, 1080];
        assert_eq!(dual_edge_work(MON_1080, false, top_own, top_reserve_for(true, 96)), top_own);

        let left_own = [60, 0, 1920, 1080];
        assert_eq!(dual_edge_work(MON_1080, false, left_own, top_reserve_for(true, 96)), left_own);

        // Negative secondary monitor keeps exact offsets and clamps without inverting.
        let neg = [-1920, -100, 0, 980];
        let neg_own = [-1920, -100, 0, 908];
        assert_eq!(dual_edge_work(neg, true, neg_own, 64), [-1920, -36, 0, 908]);

        // Tiny monitor never inverts.
        let tiny = [0, 0, 800, 100];
        let tiny_res = dual_edge_work(tiny, true, [0, 0, 800, 40], 64);
        assert!(tiny_res[1] <= tiny_res[3] && tiny_res[1] >= tiny[1] && tiny_res[3] <= tiny[3]);
    }

    #[test]
    fn dpi_from_scale_falls_back_cleanly() {
        assert_eq!(dpi_from_scale(1.0), 96);
        assert_eq!(dpi_from_scale(1.25), 120);
        assert_eq!(dpi_from_scale(1.5), 144);
        assert_eq!(dpi_from_scale(0.0), 96);
        assert_eq!(dpi_from_scale(f32::NAN), 96);
    }

    #[test]
    fn bottom_dock_suppresses_status_only_on_primary_bottom_luna_bar() {
        assert!(!luna_moves_status_for(false, false, false, false));
        assert!(luna_moves_status_for(true, false, false, false));
        assert!(!luna_moves_status_for(true, true, false, false)); // vertical side bar keeps own status
        assert!(!luna_moves_status_for(true, false, true, false)); // top bar keeps own status
        assert!(!luna_moves_status_for(true, false, false, true)); // secondary monitor bar keeps own clock/status
    }

    #[test]
    fn dock_gap_and_pulse_accent_helpers() {
        assert_eq!(dock_gap_px_for(tokens::DOCK_BOTTOM as u8, 96), 14);
        assert_eq!(dock_gap_px_for(0, 96), 0);
        assert_eq!(dock_gap_px_for(24, 96), 24);
        assert_eq!(dock_gap_px_for(99, 96), 24); // clamped to 0..=24
        assert_eq!(dock_gap_px_for(14, 144), 21);
        assert_eq!(accent_for_profile("luna05"), presets::LUNA05_ACCENT);
        assert_eq!(accent_for_profile("aurora"), presets::AURORA_ACCENT);
        assert_eq!(accent_for_profile("pulse"), presets::PULSE_ACCENT);
    }
}
