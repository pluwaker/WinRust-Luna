//! topbar flyouts: downward anchoring below top-edge triggers (e.g. Luna status capsule).

use super::*;

thread_local! {
    static PENDING_ANCHOR: Cell<Option<[i32; 4]>> = const { Cell::new(None) };
    static CAPSULE_OPEN: Cell<bool> = const { Cell::new(false) };
}

struct PendingGuard;
impl Drop for PendingGuard {
    fn drop(&mut self) {
        PENDING_ANCHOR.set(None);
    }
}

/// Pure downward placement: right-aligns a flyout of size `(w, h)` under `anchor`,
/// separated by `gap`, clamped strictly inside `work` (`[left, top, right, bottom]`).
pub(crate) fn below_rect(anchor: [i32; 4], work: [i32; 4], w: i32, h: i32, gap: i32, margin: i32) -> [i32; 4] {
    let [wl, wt, wr, wb] = work;
    let max_w = (wr - wl - 2 * margin).max(0).min(w.max(0));
    let max_h = (wb - wt - 2 * margin).max(0).min(h.max(0));
    let left_min = wl + margin;
    let left_max = (wr - margin - max_w).max(left_min);
    let top_min = wt + margin;
    let top_max = (wb - margin - max_h).max(top_min);
    let x = (anchor[2] - max_w).clamp(left_min, left_max);
    let y = (anchor[3] + gap.max(0)).clamp(top_min, top_max);
    [x, y, x + max_w, y + max_h]
}

/// Consumes any pending top-edge anchor set by `toggle_below`.
pub(super) fn take_pending() -> Option<[i32; 4]> {
    PENDING_ANCHOR.replace(None)
}

/// Marks the currently open flyout as launched from the Luna status capsule.
pub(super) fn mark_capsule() {
    CAPSULE_OPEN.set(true);
}

/// Clears the capsule-origin flag when a flyout detaches.
pub(super) fn clear_capsule() {
    CAPSULE_OPEN.set(false);
}

/// Closes the active flyout immediately only if it was opened from the Luna status capsule.
pub(crate) fn close_if_capsule() {
    if CAPSULE_OPEN.get() {
        close_now();
    }
}

/// Toggles flyout `k` anchored downward below screen rect `anchor` (`[left, top, right, bottom]`).
/// When `k == Kind::Cal`, always opens the full Calendar + Notifications panel (never month-only).
pub(crate) fn toggle_below(k: Kind, anchor: [i32; 4]) {
    let deact = DEACT.replace((None, 0));
    let island_month = k == Kind::Cal && CAL_MINI.get();
    let open_alive = !FH.get().is_null() && unsafe { IsWindow(FH.get()) } != 0;
    if should_suppress_toggle_click(FLY.get(), open_alive, deact, k, island_month, unsafe { now_ms() }) {
        return;
    }
    if k == Kind::Cal && CAL_MINI.replace(false) && FLY.get() == Some(Kind::Cal) {
        close();
    }
    let _guard = PendingGuard;
    PENDING_ANCHOR.set(Some(anchor));
    open_panel(k, None);
    if k == Kind::Cal && is_open(Kind::Cal) {
        unsafe { hover_calendar(FH.get()); }
    }
}

/// Computes the physical monitor work area (`rcWork`) for `at_main_bar`, falling back to `mon`.
pub(super) unsafe fn main_work_area(mon: [i32; 4]) -> [i32; 4] {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
    let bar_hw = crate::BAR.load(Relaxed) as HWND;
    let hmon = if !bar_hw.is_null() && IsWindow(bar_hw) != 0 {
        crate::barmon::hmon()
    } else {
        MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
        [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom]
    } else {
        mon
    }
}

#[cfg(test)]
mod tests {
    use super::below_rect;

    #[test]
    fn downward_anchor_right_aligns_and_clamps_on_normal_monitor() {
        let work = [0, 64, 1920, 1008];
        let capsule = [1668, 12, 1900, 52];
        let r = below_rect(capsule, work, 360, 420, 8, 8);
        assert_eq!(r[2], 1900);
        assert_eq!(r[0], 1540);
        assert_eq!(r[1], 72); // clamped inside rcWork top + margin (64 + 8)
        assert_eq!(r[3], 492);
        assert!(r[0] >= work[0] + 8 && r[2] <= work[2] - 8);
        assert!(r[1] >= work[1] + 8 && r[3] <= work[3] - 8);

        // When work starts at monitor top, gap places flyout exactly 8 px below capsule.
        let full_work = [0, 0, 1920, 1080];
        let r2 = below_rect(capsule, full_work, 360, 420, 8, 8);
        assert_eq!(r2, [1540, 60, 1900, 480]);
    }

    #[test]
    fn downward_anchor_clamps_inside_negative_origin_and_tiny_monitors() {
        let neg_work = [-1920, -100, 0, 900];
        let neg_cap = [-250, -88, -20, -48];
        let r = below_rect(neg_cap, neg_work, 360, 420, 8, 8);
        assert_eq!(r, [-380, -40, -20, 380]);
        assert!(r[0] >= neg_work[0] + 8 && r[2] <= neg_work[2] - 8);
        assert!(r[1] >= neg_work[1] + 8 && r[3] <= neg_work[3] - 8);

        // Capsule near left edge clamps left without spilling out.
        let left_cap = [-1910, -88, -1800, -48];
        let rl = below_rect(left_cap, neg_work, 360, 420, 8, 8);
        assert_eq!(rl[0], -1912);
        assert_eq!(rl[2], -1552);

        // Tall flyout clamps cleanly to work-area height without inverting.
        let tiny_work = [0, 64, 400, 300];
        let tiny_cap = [180, 12, 380, 52];
        let rt = below_rect(tiny_cap, tiny_work, 500, 600, 8, 8);
        assert_eq!(rt, [8, 72, 392, 292]);
        assert!(rt[0] <= rt[2] && rt[1] <= rt[3]);
    }
}
