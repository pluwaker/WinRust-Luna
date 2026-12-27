//! Luna Dynamic Island TZ §06 event priority engine, edit-mode suppression, volume coalescing, and timer banner.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Coalescing window for rapid volume updates (`120 ms`).
pub(crate) const VOL_COALESCE_MS: u64 = 120;
/// Auto-dismiss duration for the volume HUD (`1.2 s`).
pub(crate) const VOL_DISMISS_MS: u64 = 1_200;
/// Maximum lifetime before a queued/shown notification or track alert is considered stale (`5 s`).
pub(crate) const NOTIF_EXPIRY_MS: u64 = 5_000;
/// Auto-dismiss duration for a completed timer banner (`6 s`).
pub(crate) const TIMER_DONE_MS: u64 = 6_000;

static EDIT_MODE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static QUEUE: RefCell<EventQueue> = RefCell::new(EventQueue::default());
}

/// TZ §06 priority ordering (higher discriminant preempts lower).
/// `EditMode > ActiveControl > DeviceError > TimerDone > Volume > Notification > Track`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EventKind {
    Track = 1,
    Notification = 2,
    Volume = 3,
    TimerDone = 4,
    DeviceError = 5,
    ActiveControl = 6,
    EditMode = 7,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EventItem {
    pub(crate) kind: EventKind,
    pub(crate) glyph: &'static str,
    pub(crate) text: String,
    pub(crate) level: i32,
    pub(crate) created_ms: u64,
    pub(crate) until_ms: u64,
    pub(crate) key: bool,
}

/// Pure TZ §06 priority queue with volume coalescing and stale notification expiry.
#[derive(Debug, Default)]
pub(crate) struct EventQueue {
    active: Option<EventItem>,
    last_vol_ms: u64,
    pub(crate) vol_coalesced: u32,
}

impl EventQueue {
    pub(crate) fn can_preempt(current: Option<EventKind>, incoming: EventKind) -> bool {
        current.is_none_or(|cur| incoming >= cur)
    }

    pub(crate) fn should_drop_timer_done(screen: Screen) -> bool {
        screen == Screen::Exclusive
    }

    pub(crate) fn is_stale(item: &EventItem, now_ms: u64) -> bool {
        if now_ms >= item.until_ms {
            return true;
        }
        matches!(item.kind, EventKind::Notification | EventKind::Track)
            && now_ms.saturating_sub(item.created_ms) >= NOTIF_EXPIRY_MS
    }

    pub(crate) fn purge_expired(&mut self, now_ms: u64) {
        if self.active.as_ref().is_some_and(|e| Self::is_stale(e, now_ms)) {
            self.active = None;
        }
    }

    pub(crate) fn post(&mut self, item: EventItem, now_ms: u64) -> bool {
        self.purge_expired(now_ms);
        if Self::is_stale(&item, now_ms) {
            return false;
        }
        let cur = self.active.as_ref().map(|e| e.kind);
        if !Self::can_preempt(cur, item.kind) {
            return false;
        }
        if item.kind == EventKind::Volume {
            self.last_vol_ms = now_ms;
        }
        self.active = Some(item);
        true
    }

    /// Merges rapid volume changes arriving within `VOL_COALESCE_MS` (120 ms) with `VOL_DISMISS_MS` (1.2 s) expiry.
    pub(crate) fn post_volume(&mut self, glyph: &'static str, text: String, level: i32, now_ms: u64) -> bool {
        self.purge_expired(now_ms);
        if let Some(ref mut cur) = self.active {
            if cur.kind == EventKind::Volume && now_ms.saturating_sub(self.last_vol_ms) <= VOL_COALESCE_MS {
                cur.glyph = glyph;
                cur.text = text;
                cur.level = level;
                cur.until_ms = now_ms.saturating_add(VOL_DISMISS_MS);
                self.last_vol_ms = now_ms;
                self.vol_coalesced = self.vol_coalesced.saturating_add(1);
                return true;
            }
        }
        self.post(
            EventItem {
                kind: EventKind::Volume,
                glyph,
                text,
                level,
                created_ms: now_ms,
                until_ms: now_ms.saturating_add(VOL_DISMISS_MS),
                key: true,
            },
            now_ms,
        )
    }

    pub(crate) fn clear(&mut self) { self.active = None; }

    pub(crate) fn active(&mut self, now_ms: u64) -> Option<&EventItem> {
        self.purge_expired(now_ms);
        self.active.as_ref()
    }
}

/// Posts a TZ §06 event into the live island queue and updates `s.hud` if accepted.
pub(crate) fn post_hud(s: &mut State, kind: EventKind, glyph: &'static str, text: String, level: i32, ms: u64, key: bool) -> bool {
    let t = now();
    let item = EventItem { kind, glyph, text: text.clone(), level, created_ms: t, until_ms: t.saturating_add(ms), key };
    let accepted = QUEUE.with_borrow_mut(|q| {
        if (s.hover || s.pinned) && kind < EventKind::ActiveControl { return false; }
        q.post(item, t)
    });
    if accepted {
        if key { s.answer(glyph, text, level, ms); } else { s.flash(glyph, text, level, ms); }
    }
    accepted
}

/// Posts a coalesced volume event (120 ms merge, 1.2 s auto-dismiss) respecting TZ §06 priority.
pub(crate) fn post_volume(s: &mut State, glyph: &'static str, text: String, level: i32) -> bool {
    let t = now();
    let accepted = QUEUE.with_borrow_mut(|q| {
        if s.hover || s.pinned { return false; }
        q.post_volume(glyph, text.clone(), level, t)
    });
    if accepted {
        let out = QUEUE.with_borrow_mut(|q| q.active(t).cloned());
        if let Some(a) = out { s.answer(a.glyph, a.text, a.level, a.until_ms.saturating_sub(t)); }
    }
    accepted
}

/// Expires stale events (incl. 5 s notification expiry) and promotes any pending state.
pub(crate) fn expire(now_ms: u64) -> bool {
    QUEUE.with_borrow_mut(|q| { let had = q.active.is_some(); q.purge_expired(now_ms); had && q.active.is_none() })
}

/// Sets Desktop Edit Mode state (`CMD_EDIT_STATE`). While active, the Dynamic Island stays completely hidden.
pub(crate) fn set_edit_mode(on: bool) {
    EDIT_MODE.store(on, Relaxed);
}

/// Whether Desktop Edit Mode is currently suppressing the Dynamic Island.
pub(crate) fn edit_active() -> bool {
    EDIT_MODE.load(Relaxed)
}

/// Handles `CMD_EDIT_STATE` IPC from desktop widgets: hides and folds the island immediately when entering edit mode.
pub(crate) unsafe fn on_edit_state(on: bool) {
    set_edit_mode(on);
    let h = ST.with_borrow_mut(|s| {
        if on {
            let t = now();
            QUEUE.with_borrow_mut(|q| { let _ = q.post(EventItem { kind: EventKind::EditMode, glyph: "", text: String::new(), level: -1, created_ms: t, until_ms: t.saturating_add(u64::MAX / 4), key: false }, t); });
            (s.hover, s.pinned, s.block, s.hud, s.alpha, s.vw, s.vh) = (false, false, true, None, 0.0, 0.0, 0.0);
            if s.shown && !s.hwnd.is_null() {
                screens::hide(s.hwnd);
                s.shown = false;
            }
        } else {
            QUEUE.with_borrow_mut(EventQueue::clear);
        }
        s.dirty = true;
        s.hwnd
    });
    if !h.is_null() {
        SetTimer(h, TIMER, FRAME_MS, None);
    }
}

/// Posts a Timer completion banner, dropping silently over exclusive fullscreen games without stealing focus.
pub(crate) unsafe fn on_timer_done() {
    if edit_active() || EventQueue::should_drop_timer_done(screen()) {
        return;
    }
    let msg = t!("Таймер закончился", "Timer finished", ar: "انتهى المؤقّت", tw: "計時器時間到", zh: "计时结束", es: "Temporizador terminado", uk: "Таймер завершився", fr: "Minuteur terminé", de: "Timer abgelaufen", tr: "Zamanlayıcı bitti", pl: "Minutnik zakończony");
    let h = ST.with_borrow_mut(|s| {
        s.timer_end = 0;
        let _ = post_hud(s, EventKind::TimerDone, G_TIMER, msg.to_string(), -1, TIMER_DONE_MS, false);
        s.hwnd
    });
    windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x40);
    if !h.is_null() {
        SetTimer(h, TIMER, FRAME_MS, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(kind: EventKind, text: &str, created: u64, ttl: u64) -> EventItem {
        EventItem { kind, glyph: "", text: text.into(), level: -1, created_ms: created, until_ms: created + ttl, key: false }
    }

    #[test]
    fn tz06_priority_order_and_preemption() {
        assert!(EventKind::EditMode > EventKind::ActiveControl);
        assert!(EventKind::ActiveControl > EventKind::DeviceError);
        assert!(EventKind::DeviceError > EventKind::TimerDone);
        assert!(EventKind::TimerDone > EventKind::Volume);
        assert!(EventKind::Volume > EventKind::Notification);
        assert!(EventKind::Notification > EventKind::Track);

        let mut q = EventQueue::default();
        assert!(q.post(mk(EventKind::Track, "T", 0, 2000), 0));
        assert!(q.post(mk(EventKind::Volume, "V", 100, 1200), 100));
        assert!(!q.post(mk(EventKind::Notification, "N", 200, 4000), 200));
        assert!(q.post(mk(EventKind::TimerDone, "Timer", 300, 6000), 300));
        assert!(!q.post_volume("", String::new(), 50, 350));
        assert!(q.post(mk(EventKind::DeviceError, "Err", 400, 1500), 400));
        assert!(q.post(mk(EventKind::ActiveControl, "Drag", 500, 1000), 500));
        assert!(q.post(mk(EventKind::EditMode, "Edit", 600, 1000), 600));
        assert_eq!(q.active(600).unwrap().kind, EventKind::EditMode);
    }

    #[test]
    fn notification_expires_after_five_seconds_and_volume_coalesces() {
        let mut q = EventQueue::default();
        assert!(!q.post(mk(EventKind::Notification, "Stale", 1_000, 10_000), 1_000 + NOTIF_EXPIRY_MS));
        assert!(q.post(mk(EventKind::Notification, "Fresh", 1_000, 10_000), 1_000));
        assert!(q.active(1_000 + NOTIF_EXPIRY_MS - 1).is_some());
        assert!(q.active(1_000 + NOTIF_EXPIRY_MS).is_none());

        assert!(q.post_volume("v", String::new(), 20, 2_000));
        assert!(q.post_volume("v", String::new(), 35, 2_060));
        assert!(q.post_volume("v", String::new(), 50, 2_120));
        assert_eq!(q.vol_coalesced, 2);
        let a = q.active(2_120).unwrap();
        assert_eq!((a.level, a.until_ms), (50, 2_120 + VOL_DISMISS_MS));
        assert!(q.active(2_120 + VOL_DISMISS_MS).is_none());
    }

    #[test]
    fn edit_mode_suppression_and_exclusive_fullscreen_timer_drop() {
        set_edit_mode(true);
        assert!(edit_active());
        set_edit_mode(false);
        assert!(!edit_active());
        assert!(EventQueue::should_drop_timer_done(Screen::Exclusive));
        assert!(!EventQueue::should_drop_timer_done(Screen::Full));
        assert!(!EventQueue::should_drop_timer_done(Screen::Free));
    }
}
