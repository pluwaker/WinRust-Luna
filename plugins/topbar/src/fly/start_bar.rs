//! topbar flyouts: the scrollbar of Start's list, for a pen or a mouse without a wheel (#3169). The macOS layout scrolls by
//! rows, the other two by logical px; an open pinned group covers the list, so there is no bar then.

use super::*;
use winrust_common::scrollbar::{Bar, Press};

const STRIP_W: i32 = 14; // what takes the press, logical px
const CARET_TIMER: usize = 9;

thread_local! {
    static GRAB: Cell<Option<i32>> = const { Cell::new(None) }; // the thumb is held: px below its top
    static BLINK_HW: Cell<isize> = const { Cell::new(0) };
    static CLEAR_HOT: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn caret_tick(hw: HWND, _: u32, _: usize, _: u32) {
    if IsWindow(hw) != 0 && is_open(Kind::Start) && crate::luna::active() {
        let rc = r(20, 18, size(Kind::Start).0 - 20, 58);
        InvalidateRect(hw, &rc, 0);
    } else {
        KillTimer(hw, CARET_TIMER);
        BLINK_HW.set(0);
    }
}

pub(super) unsafe fn start_blink(hw: HWND) {
    ime::reset_blink();
    BLINK_HW.set(hw as isize);
    SetTimer(hw, CARET_TIMER, 530, Some(caret_tick));
}

/// Logical rect `[left, top, right, bottom]` of Luna's Start search clear (`×`) button.
pub(super) fn luna_clear_rect_dip(w: i32) -> [i32; 4] { [w - 92, 22, w - 62, 54] }

pub(super) fn luna_clear_rect(w: i32) -> RECT {
    let [l, t, ri, b] = luna_clear_rect_dip(w);
    r(l, t, ri, b)
}

pub(super) fn clear_hot() -> bool { CLEAR_HOT.get() }

fn clear_hit(w: i32, query_non_empty: bool, x: i32, y: i32) -> bool {
    if !query_non_empty { return false; }
    let rc = luna_clear_rect(w);
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

pub(super) unsafe fn update_clear_hover(hw: HWND, x: i32, y: i32) {
    let active = crate::luna::active() && QUERY.with_borrow(|q| !q.is_empty());
    let next = active && clear_hit(size(Kind::Start).0, true, x, y);
    if CLEAR_HOT.replace(next) != next {
        let rc = luna_clear_rect(size(Kind::Start).0);
        InvalidateRect(hw, &rc, 0);
    }
}

pub(super) unsafe fn try_clear_click(hw: HWND, x: i32, y: i32) -> bool {
    if !crate::luna::active() { return false; }
    let non_empty = QUERY.with_borrow(|q| !q.is_empty());
    if !clear_hit(size(Kind::Start).0, non_empty, x, y) { return false; }
    QUERY.set(String::new());
    ime::reset_query_caret();
    ime::reset_blink();
    QUERY_GEN.set(QUERY_GEN.get().wrapping_add(1));
    SCROLL.set(0);
    SCROLL_Y.set(0);
    reset_rail_scroll();
    reset_start_wheel();
    SEL.set(0);
    CHOSEN.set(false);
    CLEAR_HOT.set(false);
    InvalidateRect(hw, null(), 0);
    repaint_bar();
    true
}

/// The bar and the logical x of its strip's right end. Takes the app list's lock: never call it with that held.
fn bar() -> Option<(Bar, i32)> {
    if OPEN_PIN_GROUP.get().is_some() && QUERY.with_borrow(|q| q.is_empty()) {
        return None;
    }
    let (w, h) = size(Kind::Start);
    let (top, view, max, page, right) = if crate::start_win7() {
        let view = win7::rows_avail(h);
        (win7::TOP_MARGIN, view, win7_max_scroll(), view, win7::list_end())
    } else if crate::start_mac() {
        let st = start_step();
        let right = if links_on() { list_right(w) + 3 } else { w }; // up to the line before the links
        (list_y(), start_h() - foot() - list_y(), (scroll_max() / st) as i32, (start_rows() / st) as i32, right)
    } else {
        let view = start_vp_bottom() - list_y();
        (list_y(), view, max_scroll_y(start_layout(w).content_h), view, w)
    };
    let bar = Bar { top: sc(top + 2), len: sc(view - 4), page, max, min_thumb: sc(32) };
    bar.thumb(0).map(|_| (bar, right))
}

fn scroll() -> i32 {
    if crate::start_mac() { (SCROLL.get() / start_step()) as i32 } else { SCROLL_Y.get() }
}

unsafe fn go(hw: HWND, to: i32) {
    if scroll() == to {
        return;
    }
    if crate::start_mac() {
        SCROLL.set(to as usize * start_step());
    } else {
        SCROLL_Y.set(to);
        clear_tile_glide();
    }
    InvalidateRect(hw, null(), 0);
}

/// Where a press scrolls; None when everything fits.
pub(super) fn strip() -> Option<RECT> {
    bar().map(|(b, right)| RECT { left: sc(right - STRIP_W), top: b.top, right: sc(right), bottom: b.top + b.len })
}

/// The thumb: thin at rest, wider while it is pointed at or held.
pub(super) unsafe fn paint(dc: HDC) {
    let Some((b, right)) = bar() else { return };
    let Some((top, bottom)) = b.thumb(scroll()) else { return };
    let (held, lit) = (GRAB.get().is_some(), OVER.get() == Some(Act::StartScroll));
    let w = sc(if held || lit { 8 } else { 4 });
    let right = sc(right - 3);
    fill(dc, RECT { left: right - w, top, right, bottom }, mix(pal().bg, pal().text, if held { 0.55 } else if lit { 0.42 } else { 0.28 }), w);
}

pub(super) unsafe fn press(hw: HWND, y: i32) {
    let Some((b, _)) = bar() else { return };
    match b.press(scroll(), y) {
        Some(Press::Grab(at)) => {
            GRAB.set(Some(at));
            SetCapture(hw);
        }
        Some(Press::Page(to)) => go(hw, to),
        None => {}
    }
}

/// The pointer moved to height `y`: true while it holds the thumb.
pub(super) unsafe fn drag(hw: HWND, y: i32) -> bool {
    let Some(at) = GRAB.get() else { return false };
    if let Some((b, _)) = bar() {
        go(hw, b.drag(at, y));
    }
    true
}

/// The pointer came onto the strip: it is at the panel's edge, so leaving the panel must be noticed too.
pub(super) unsafe fn entered(hw: HWND) {
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
    TrackMouseEvent(&mut track);
}

/// The pointer left the panel: the thumb is thin again.
pub(super) unsafe fn left(hw: HWND) {
    if OVER.get() == Some(Act::StartScroll) {
        OVER.set(None);
        InvalidateRect(hw, null(), 0);
    }
}

/// The button came up: true when it held the thumb.
pub(super) unsafe fn release(hw: HWND) -> bool {
    let held = forget();
    if held {
        ReleaseCapture();
        InvalidateRect(hw, null(), 0);
    }
    held
}

/// The capture went elsewhere or Start closed: true when the thumb was held.
pub(super) fn forget() -> bool {
    let hw = BLINK_HW.replace(0) as HWND;
    if !hw.is_null() { unsafe { KillTimer(hw, CARET_TIMER); } }
    CLEAR_HOT.set(false);
    GRAB.take().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luna_search_visibility_and_clear_button_bounds() {
        // Luna keeps Start search visible even when NoStartSearch is set and query is empty (A09).
        assert!(super::super::start::search_visible_for(true, true, true, false));
        assert!(!super::super::start::search_visible_for(false, true, true, false));
        assert!(super::super::start::search_visible_for(false, true, false, false));
        let [l, t, ri, b] = luna_clear_rect_dip(560);
        // Clear button sits left of Act::Keyboard (w - 58 = 502) with no overlap and generous click target.
        assert!(ri <= 560 - 58 && ri - l >= 28 && b - t >= 28);
        SCALE.set(1.0);
        assert!(!clear_hit(560, false, (l + ri) / 2, (t + b) / 2));
        assert!(clear_hit(560, true, (l + ri) / 2, (t + b) / 2));
        assert!(!clear_hit(560, true, 560 - 40, 38)); // inside Keyboard button, not Clear
    }
}
