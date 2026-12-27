//! Pure layout, sizing, and hit-testing for Luna's top-right status capsule (`SYS_CAP_H = 40` DIP).

use winrust_common::luna::{layout, tokens};

/// Minimum interactive hit width for every capsule slot (DIP).
pub(crate) const MIN_SLOT_DIP: i32 = 32;
/// Horizontal outer padding inside the capsule pill (DIP).
pub(crate) const PAD_X_DIP: i32 = 6;
/// Rounded hover pill highlight opacity (`rgba(255, 255, 255, 0.12)`).
pub(crate) const HOVER_ALPHA: u8 = 31;

/// Interactive slots inside the top-right status capsule, ordered left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Net,
    Vol,
    Bat,
    Lang,
    Notif,
    Clock,
}

/// Slot bounds in DIP relative to the capsule's top-left corner (`[left, right)` x `[top, bottom)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotRect {
    pub(crate) slot: Slot,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl SlotRect {
    #[cfg(test)]
    #[inline]
    pub(crate) fn width(self) -> i32 {
        self.right - self.left
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// Converts this slot's horizontal span into physical pixel bounds `[left, top, right, bottom]`.
    pub(crate) fn to_px(self, dpi: u32, cap_w: i32, cap_h: i32) -> [i32; 4] {
        let l = layout::dip_to_px(self.left, dpi).clamp(0, cap_w);
        let r = layout::dip_to_px(self.right, dpi).clamp(l, cap_w);
        [l, 0, r, cap_h.max(0)]
    }
}

/// Computed slot layout for a given capsule snapshot. Zero heap allocations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CapsuleLayout {
    pub(crate) width_dip: i32,
    pub(crate) height_dip: i32,
    slots: [Option<SlotRect>; 6],
    pub(crate) count: usize,
}

/// Compact volume readout shown beside the speaker icon.
pub(crate) fn vol_label(pct: i32, muted: bool) -> String {
    if muted {
        "—".into()
    } else if pct >= 0 {
        format!("{pct}%")
    } else {
        "--".into()
    }
}

/// Unread notification badge/dot is hidden when Do Not Disturb (`quiet`) is active or unread count is 0.
pub(crate) const fn notif_badge_visible(unread: usize, quiet: bool) -> bool {
    unread > 0 && !quiet
}

fn vol_width_dip(vol_text: &str) -> i32 {
    match vol_text.chars().count() {
        0..=1 => 44,
        2 => 50,
        3 => 56,
        _ => 62,
    }
    .max(MIN_SLOT_DIP)
}

fn bat_width_dip(bat_pct: i32) -> i32 {
    if bat_pct >= 100 { 60 } else { 52 }.max(MIN_SLOT_DIP)
}

fn lang_width_dip(lang: &str) -> i32 {
    let chars = lang.chars().count().clamp(1, 5) as i32;
    (14 + chars * 9).max(38).max(MIN_SLOT_DIP)
}

impl CapsuleLayout {
    /// Builds left-to-right slot rectangles for the capsule. `Bat` is omitted when `bat_pct < 0`.
    pub(crate) fn compute(vol_text: &str, lang: &str, bat_pct: i32) -> Self {
        let h = tokens::SYS_CAP_H;
        let mut slots = [None; 6];
        let mut count = 0usize;
        let mut x = PAD_X_DIP;
        let mut push = |slot: Slot, w: i32| {
            let w = w.max(MIN_SLOT_DIP);
            slots[count] = Some(SlotRect { slot, left: x, top: 0, right: x + w, bottom: h });
            count += 1;
            x += w;
        };
        push(Slot::Net, 36);
        push(Slot::Vol, vol_width_dip(vol_text));
        if bat_pct >= 0 {
            push(Slot::Bat, bat_width_dip(bat_pct));
        }
        push(Slot::Lang, lang_width_dip(lang));
        push(Slot::Notif, 34);
        push(Slot::Clock, 56);
        let width_dip = x + PAD_X_DIP;
        Self { width_dip, height_dip: h, slots, count }
    }

    pub(crate) fn slots(&self) -> impl Iterator<Item = SlotRect> + '_ {
        self.slots[..self.count].iter().copied().flatten()
    }

    pub(crate) fn find(&self, slot: Slot) -> Option<SlotRect> {
        self.slots().find(|s| s.slot == slot)
    }

    /// Hit-tests DIP coordinates relative to the capsule top-left corner.
    #[cfg(test)]
    pub(crate) fn hit_dip(&self, x: i32, y: i32) -> Option<Slot> {
        self.slots().find(|s| s.contains(x, y)).map(|s| s.slot)
    }

    /// Returns physical pixel `[left, top, right, bottom]` bounds for `slot`.
    pub(crate) fn slot_px(&self, slot: Slot, dpi: u32, cap_w: i32, cap_h: i32) -> Option<[i32; 4]> {
        self.find(slot).map(|sr| sr.to_px(dpi, cap_w, cap_h))
    }

    /// Hit-tests physical pixel coordinates relative to the capsule client area.
    pub(crate) fn hit_px(&self, x: i32, y: i32, dpi: u32, cap_w: i32, cap_h: i32) -> Option<Slot> {
        if x < 0 || y < 0 || x >= cap_w || y >= cap_h {
            return None;
        }
        self.slots().find(|sr| {
            let [l, t, r, b] = sr.to_px(dpi, cap_w, cap_h);
            x >= l && x < r && y >= t && y < b
        }).map(|sr| sr.slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_layout_has_five_slots_without_battery() {
        let lay = CapsuleLayout::compute("64%", "ENG", -1);
        let kinds: Vec<Slot> = lay.slots().map(|s| s.slot).collect();
        assert_eq!(kinds, vec![Slot::Net, Slot::Vol, Slot::Lang, Slot::Notif, Slot::Clock]);
        assert!(lay.find(Slot::Bat).is_none());
        assert_eq!(lay.height_dip, tokens::SYS_CAP_H);
        assert_eq!(lay.height_dip, 40);
        for s in lay.slots() {
            assert!(s.width() >= MIN_SLOT_DIP, "{:?} too narrow: {}", s.slot, s.width());
            assert_eq!(s.top, 0);
            assert_eq!(s.bottom, 40);
        }
    }

    #[test]
    fn laptop_layout_has_six_slots_with_battery() {
        let lay = CapsuleLayout::compute("100%", "РУС", 85);
        let kinds: Vec<Slot> = lay.slots().map(|s| s.slot).collect();
        assert_eq!(kinds, vec![Slot::Net, Slot::Vol, Slot::Bat, Slot::Lang, Slot::Notif, Slot::Clock]);
        assert!(lay.find(Slot::Bat).is_some());
        for s in lay.slots() {
            assert!(s.width() >= MIN_SLOT_DIP, "{:?} too narrow: {}", s.slot, s.width());
        }
        // 100% battery gets slightly wider slot than 85%.
        let full = CapsuleLayout::compute("100%", "РУС", 100);
        assert!(full.find(Slot::Bat).unwrap().width() > lay.find(Slot::Bat).unwrap().width());
    }

    #[test]
    fn hit_boundaries_are_contiguous_and_half_open() {
        let lay = CapsuleLayout::compute("50%", "EN", 70);
        assert_eq!(lay.hit_dip(-1, 20), None);
        assert_eq!(lay.hit_dip(0, 20), None); // left padding
        assert_eq!(lay.hit_dip(lay.width_dip - 1, 20), None); // right padding
        assert_eq!(lay.hit_dip(20, -1), None);
        assert_eq!(lay.hit_dip(20, 40), None);

        let all: Vec<SlotRect> = lay.slots().collect();
        for (i, sr) in all.iter().enumerate() {
            assert_eq!(lay.hit_dip(sr.left, 0), Some(sr.slot));
            assert_eq!(lay.hit_dip(sr.right - 1, 39), Some(sr.slot));
            if let Some(next) = all.get(i + 1) {
                assert_eq!(sr.right, next.left, "gap between {:?} and {:?}", sr.slot, next.slot);
                assert_eq!(lay.hit_dip(sr.right, 20), Some(next.slot));
            }
        }
    }

    #[test]
    fn hit_px_scales_cleanly_at_125_and_150_percent_dpi() {
        let lay = CapsuleLayout::compute("100%", "РУС", 42);
        for dpi in [96_u32, 120, 144, 192] {
            let cw = layout::dip_to_px(lay.width_dip, dpi);
            let ch = layout::dip_to_px(lay.height_dip, dpi);
            for sr in lay.slots() {
                let [l, t, r, b] = lay.slot_px(sr.slot, dpi, cw, ch).unwrap();
                assert!(l < r && t == 0 && b == ch);
                assert_eq!(lay.hit_px(l, ch / 2, dpi, cw, ch), Some(sr.slot));
                assert_eq!(lay.hit_px(r - 1, ch / 2, dpi, cw, ch), Some(sr.slot));
            }
            assert_eq!(lay.hit_px(-1, ch / 2, dpi, cw, ch), None);
            assert_eq!(lay.hit_px(cw, ch / 2, dpi, cw, ch), None);
        }
    }

    #[test]
    fn vol_label_and_notif_badge_rules() {
        assert_eq!(vol_label(64, false), "64%");
        assert_eq!(vol_label(0, false), "0%");
        assert_eq!(vol_label(64, true), "—");
        assert_eq!(vol_label(-1, false), "--");

        assert!(!notif_badge_visible(0, false));
        assert!(notif_badge_visible(1, false));
        assert!(notif_badge_visible(9, false));
        assert!(!notif_badge_visible(5, true)); // Do Not Disturb suppresses badge
    }
}
