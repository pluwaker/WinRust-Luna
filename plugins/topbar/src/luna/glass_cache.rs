//! Thread-local screen backdrop cache for Luna optical glass surfaces (`Dock`, `Capsule`, `Island`).
#![allow(unsafe_op_in_unsafe_fn)]

use std::{cell::RefCell, time::{Duration, Instant}};
use winrust_common::luna::glass_lens;
use windows_sys::Win32::Foundation::HWND;

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Dock = 0,
    Capsule = 1,
    Island = 2,
}

struct CachedBackdrop {
    sx: i32,
    sy: i32,
    bw: i32,
    bh: i32,
    at: Instant,
    px: Vec<u32>,
}

thread_local! {
    static SLOTS: RefCell<[Option<CachedBackdrop>; 3]> = const { RefCell::new([None, None, None]) };
}

/// Drops all cached screen backdrops (display/DPI/wallpaper/profile change).
pub(crate) fn invalidate() {
    SLOTS.with_borrow_mut(|s| {
        s[0] = None;
        s[1] = None;
        s[2] = None;
    });
}

/// Ensures `slot` holds a fresh backdrop covering `req = (rx, ry, rw, rh)` (re-capturing `capture_rect`
/// only when missing, expired past `ttl_ms`, or not containing `req`), then passes `(&px, sx, sy, bw, bh)` to `f`.
pub(crate) unsafe fn with_backdrop(
    slot: Slot,
    exclude: &[HWND],
    req: (i32, i32, i32, i32),
    capture_rect: (i32, i32, i32, i32),
    ttl_ms: u64,
    f: impl FnOnce(&[u32], i32, i32, i32, i32),
) -> bool {
    let ttl = Duration::from_millis(ttl_ms);
    let (rx, ry, rw, rh) = req;
    let (cx, cy, cw, ch) = capture_rect;
    let idx = slot as usize;
    SLOTS.with_borrow_mut(|slots| {
        let valid = slots[idx].as_ref().is_some_and(|c| {
            c.at.elapsed() < ttl
                && c.sx <= rx
                && c.sy <= ry
                && c.sx + c.bw >= rx + rw
                && c.sy + c.bh >= ry + rh
        });
        if !valid {
            let cap = glass_lens::capture_screen_excluding(exclude, cx, cy, cw, ch)
                .map(|px| CachedBackdrop { sx: cx, sy: cy, bw: cw, bh: ch, at: Instant::now(), px });
            if let Some(next) = cap {
                slots[idx] = Some(next);
            } else if slots[idx].as_ref().is_none_or(|c| {
                c.sx > rx || c.sy > ry || c.sx + c.bw < rx + rw || c.sy + c.bh < ry + rh
            }) {
                return false;
            }
        }
        if let Some(c) = slots[idx].as_ref() {
            f(&c.px, c.sx, c.sy, c.bw, c.bh);
            true
        } else {
            false
        }
    })
}
