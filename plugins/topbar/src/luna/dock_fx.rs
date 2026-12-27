//! Luna dock hover magnification curve (pure state + timing, zero idle repaints).
//! Rises in 120 ms, returns in 150 ms, smooth cosine falloff across neighboring app buttons.
//! Strictly disabled when `dock_magnify` is false or Windows animations are off (`SPI_GETCLIENTAREAANIMATION`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;

/// Hover rise duration in milliseconds.
pub(crate) const RISE_MS: f32 = 120.0;
/// Hover return duration in milliseconds.
pub(crate) const RETURN_MS: f32 = 150.0;
/// Neighbor distance (in button slots) at which the cosine falloff reaches zero.
pub(crate) const FALLOFF_RADIUS: f32 = 2.0;

/// Smooth cosine falloff in `[0.0, 1.0]` for slot distance `dist`.
/// Center (`dist == 0`) is `1.0`, immediate neighbor (`dist == 1`) is `0.5`, `|dist| >= 2` is `0.0`.
pub(crate) fn falloff(dist: f32) -> f32 {
    if !dist.is_finite() { return 0.0; }
    let d = dist.abs();
    if d >= FALLOFF_RADIUS { return 0.0; }
    0.5 * (1.0 + (PI * d / FALLOFF_RADIUS).cos())
}

/// Target magnification factor for slot `idx` given optional `hovered` slot and `magnify_pct` (`100..=150`).
#[cfg(test)]
pub(crate) fn target_scale(hovered: Option<usize>, idx: usize, magnify_pct: u8, enabled: bool) -> f32 {
    if !enabled { return 1.0; }
    let Some(h) = hovered else { return 1.0 };
    let bonus = (magnify_pct.clamp(100, 150) as f32 - 100.0) / 100.0;
    if bonus <= 0.0 { return 1.0; }
    let d = idx.abs_diff(h) as f32;
    1.0 + bonus * falloff(d)
}

/// Pure per-slot hover magnification state machine.
#[derive(Default)]
pub(crate) struct MagnifyState {
    slots: HashMap<usize, (f32, u64)>,
}

impl MagnifyState {
    /// Clears all in-flight magnification slots.
    pub(crate) fn reset(&mut self) {
        self.slots.clear();
    }

    /// Advances slot `idx` toward its target magnification factor using `now_ms`.
    /// Returns `(scale_factor, still_animating)`.
    pub(crate) fn step(
        &mut self,
        idx: usize,
        hovered: Option<usize>,
        now_ms: u64,
        dock_magnify: bool,
        magnify_pct: u8,
        animations_on: bool,
    ) -> (f32, bool) {
        let enabled = dock_magnify && animations_on && magnify_pct > 100;
        if !enabled {
            self.slots.clear();
            return (1.0, false);
        }
        let target = hovered.map_or(0.0, |h| falloff(idx.abs_diff(h) as f32));
        let cur = if let Some(&(prev, last_ms)) = self.slots.get(&idx) {
            let dt = now_ms.saturating_sub(last_ms).min(200) as f32;
            let next = if prev < target {
                (prev + dt / RISE_MS).min(target)
            } else if prev > target {
                (prev - dt / RETURN_MS).max(target)
            } else {
                prev
            };
            if next <= 0.0 && target <= 0.0 {
                self.slots.remove(&idx);
                0.0
            } else {
                self.slots.insert(idx, (next, now_ms));
                next
            }
        } else if target > 0.0 {
            self.slots.insert(idx, (0.0, now_ms));
            0.0
        } else {
            return (1.0, false);
        };
        let bonus = (magnify_pct.clamp(100, 150) as f32 - 100.0) / 100.0;
        let animating = (cur - target).abs() > f32::EPSILON;
        (1.0 + bonus * cur, animating)
    }

    #[cfg(test)]
    fn active_slots(&self) -> usize {
        self.slots.len()
    }
}

thread_local! {
    static STATE: RefCell<MagnifyState> = RefCell::new(MagnifyState::default());
}

/// Clears thread-local hover magnification state (called when Luna turns off or bar destroys).
pub(crate) fn reset() {
    STATE.with_borrow_mut(MagnifyState::reset);
}

/// Computes `(icon_px, top_y)` for a compact dock app icon at slot `idx`.
/// For non-Luna styles, disabled magnification, or animations off, returns the exact legacy size and y.
pub(crate) unsafe fn compact_icon(
    idx: usize,
    hot: i32,
    count: usize,
    base_fit: i32,
    top_bound: i32,
    mid: i32,
    th: f32,
    tp: f32,
) -> (i32, i32) {
    let base_isz = (base_fit as f32 * (1.0 - 0.10 * tp)) as i32;
    let legacy_y = mid - base_isz / 2 - super::sc(2) - (super::sc(1) as f32 * th) as i32;
    if !super::active() {
        return (base_isz, legacy_y);
    }
    let hovered = (hot > 0 && (hot as usize) < count).then_some(hot as usize);
    let now = super::now_ms();
    let (scale, animating) = STATE.with_borrow_mut(|st| {
        st.step(
            idx,
            hovered,
            now,
            super::media_source::dock_magnify(),
            super::media_source::dock_magnify_pct(),
            winrust_common::motion::enabled(),
        )
    });
    if animating {
        super::BUSY.set(true);
    }
    if scale <= 1.0001 {
        return (base_isz, legacy_y);
    }
    let max_isz = (super::bar_h() - super::sc(8)).max(base_isz);
    let isz = ((base_isz as f32 * scale).round() as i32).min(max_isz);
    let grow = isz - base_isz;
    let iy = (legacy_y - grow).max(top_bound + super::sc(1));
    (isz, iy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_falloff_is_symmetric_and_bounded() {
        assert!((falloff(0.0) - 1.0).abs() < 1e-6);
        assert!((falloff(1.0) - 0.5).abs() < 1e-6);
        assert!((falloff(-1.0) - 0.5).abs() < 1e-6);
        assert_eq!(falloff(2.0), 0.0);
        assert_eq!(falloff(3.5), 0.0);
        assert_eq!(falloff(f32::NAN), 0.0);
        assert!(falloff(0.5) > falloff(1.0) && falloff(1.0) > falloff(1.5));
    }

    #[test]
    fn target_scale_respects_pct_clamps_and_enable_flag() {
        assert_eq!(target_scale(Some(2), 2, 125, false), 1.0);
        assert_eq!(target_scale(None, 2, 125, true), 1.0);
        assert!((target_scale(Some(2), 2, 125, true) - 1.25).abs() < 1e-6);
        assert!((target_scale(Some(2), 3, 125, true) - 1.125).abs() < 1e-6);
        assert!((target_scale(Some(2), 1, 125, true) - 1.125).abs() < 1e-6);
        assert_eq!(target_scale(Some(2), 4, 125, true), 1.0);
        assert!((target_scale(Some(0), 0, 200, true) - 1.50).abs() < 1e-6);
        assert_eq!(target_scale(Some(0), 0, 80, true), 1.0);
    }

    #[test]
    fn rise_is_120ms_and_return_is_150ms() {
        let mut st = MagnifyState::default();
        // First hover sample starts at 0.0 and marks animating.
        let (s0, a0) = st.step(2, Some(2), 1_000, true, 125, true);
        assert!((s0 - 1.0).abs() < 1e-6 && a0);

        // Halfway through 120 ms rise -> ~1.125 and still animating.
        let (s60, a60) = st.step(2, Some(2), 1_060, true, 125, true);
        assert!((s60 - 1.125).abs() < 1e-4 && a60);

        // Complete rise at +120 ms -> exact 1.25 and settled.
        let (s120, a120) = st.step(2, Some(2), 1_120, true, 125, true);
        assert!((s120 - 1.25).abs() < 1e-6 && !a120);

        // Hover leaves: halfway through 150 ms return (+75 ms) -> ~1.125 and animating.
        let (r75, ar75) = st.step(2, None, 1_195, true, 125, true);
        assert!((r75 - 1.125).abs() < 1e-4 && ar75);

        // Complete return at +150 ms -> exact 1.0, settled, and slot pruned.
        let (r150, ar150) = st.step(2, None, 1_270, true, 125, true);
        assert!((r150 - 1.0).abs() < 1e-6 && !ar150);
        assert_eq!(st.active_slots(), 0);
    }

    #[test]
    fn disabled_or_reduced_motion_bypasses_and_clears_state() {
        let mut st = MagnifyState::default();
        let _ = st.step(1, Some(1), 100, true, 150, true);
        let (s, a) = st.step(1, Some(1), 160, true, 150, true);
        assert!(s > 1.0 && a && st.active_slots() == 1);

        // Windows animations off immediately disables and clears.
        let (s_rm, a_rm) = st.step(1, Some(1), 170, true, 150, false);
        assert_eq!(s_rm, 1.0);
        assert!(!a_rm);
        assert_eq!(st.active_slots(), 0);

        // dock_magnify = false immediately disables and clears.
        let _ = st.step(1, Some(1), 200, true, 150, true);
        let (s_off, a_off) = st.step(1, Some(1), 260, false, 150, true);
        assert_eq!(s_off, 1.0);
        assert!(!a_off);
        assert_eq!(st.active_slots(), 0);
    }
}
