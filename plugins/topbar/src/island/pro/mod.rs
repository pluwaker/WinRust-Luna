//! Island Pro: live monitor pills, wave border, and 7-tab OLED dashboard (no AI Chat, no Phone QR, no Voice, no mascots).

use super::*;
use winrust_common::luna::{
    island_state::{self, ReminderItem, ShelfItem, TimerHudSnapshot},
    store::NoteItem,
};

mod drop;
mod input;
mod input_actions;
pub(super) mod monitors;
mod monitors_scan;
pub(super) mod pill;
pub(super) mod shape;
pub(super) mod tab_clip_shelf;
pub(super) mod tab_home;
pub(super) mod tab_text_note;
pub(super) mod tab_weather_ctrl;
pub(super) mod tabs;
pub(super) mod viz;
mod viz_draw;
pub(super) mod wave;

#[cfg(test)] mod shape_test;
#[cfg(test)] mod snapshot_m6_test;
#[cfg(test)] mod viz_test;

use tabs::Tab;
use wave::PillSprings;

pub(super) struct ProState {
    tab: Tab,
    user_pinned: bool,
    focus: u8, // 0 none, 1 note draft, 2 reminder input, 3 clip search, 4 text editor
    clip_query: String,
    clip_scroll: usize,
    shelf: Vec<ShelfItem>,
    text_buf: String,
    text_toast: Option<(String, bool)>,
    note_tab: usize,
    notes: Vec<NoteItem>,
    note_draft: String,
    timer: TimerHudSnapshot,
    rem_input: String,
    reminders: Vec<ReminderItem>,
    weather_weekly: bool,
    brightness: i32,
    springs: PillSprings,
    loaded: bool,
}

impl Default for ProState {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            user_pinned: false,
            focus: 0,
            clip_query: String::new(),
            clip_scroll: 0,
            shelf: Vec::new(),
            text_buf: String::new(),
            text_toast: None,
            note_tab: 0,
            notes: Vec::new(),
            note_draft: String::new(),
            timer: TimerHudSnapshot::default(),
            rem_input: String::new(),
            reminders: Vec::new(),
            weather_weekly: false,
            brightness: 70,
            springs: PillSprings::new(NUB.0, NUB.1),
            loaded: false,
        }
    }
}

thread_local! {
    pub(super) static PRO: RefCell<ProState> = RefCell::new(ProState::default());
}

pub(super) fn enabled() -> bool {
    crate::luna::active() && crate::luna::media_source::island_dashboard()
}

pub(super) fn user_pinned() -> bool {
    enabled() && PRO.with_borrow(|p| p.user_pinned)
}

pub(super) fn ensure_loaded() {
    PRO.with_borrow_mut(|p| {
        if p.loaded { return; }
        p.loaded = true;
        p.shelf = island_state::load_shelf();
        p.reminders = island_state::load_reminders();
        if let Some(t) = island_state::load_timer_hud() { p.timer = t; }
        input::load_note_tab(p);
    });
}

pub(super) fn add_shelf_items(items: Vec<ShelfItem>) {
    PRO.with_borrow_mut(|p| {
        for it in items {
            if !p.shelf.iter().any(|x| x.path.eq_ignore_ascii_case(&it.path)) {
                p.shelf.push(it);
            }
        }
        let _ = island_state::save_shelf(&p.shelf);
    });
    ST.with_borrow_mut(|s| s.dirty = true);
}

pub(super) fn expanded_body_h(h: i32) -> i32 {
    if media().is_some_and(|m| m.playing) && crate::luna::media_source::island_wave() { (h - sc(viz::DROP_ROOM_DIP as i32)).max(1) } else { h }
}

/// Target logical `(width, height)` when Island Pro handles sizing.
pub(super) fn dims(size: Size, has_media: bool) -> Option<(f32, f32)> {
    if !enabled() { return None; }
    match size {
        Size::Expanded => {
            let extra = if has_media && media().is_some_and(|m| m.playing) && crate::luna::media_source::island_wave() { viz::DROP_ROOM_DIP } else { 0.0 };
            Some((tabs::DASH_W, tabs::DASH_H + extra))
        }
        Size::Compact | Size::Nub | Size::Hidden => {
            let snap = monitors::snapshot();
            let playing = has_media && media().is_some_and(|m| m.playing);
            let kind = monitors::pick_pill(&snap, now(), playing, crate::luna::media_source::island_idle_pill());
            if kind == monitors::PillKind::Hidden {
                None
            } else {
                Some(pill::pill_dims(kind, &snap))
            }
        }
        _ => None,
    }
}

/// Whether the collapsed pill should accept clicks right now (Reminder `+10 мин`/`✓` or Dashboard open).
pub(super) fn pill_interactive() -> bool {
    if !enabled() { return false; }
    let snap = monitors::snapshot();
    let playing = media().is_some_and(|m| m.playing);
    let kind = monitors::pick_pill(&snap, now(), playing, crate::luna::media_source::island_idle_pill());
    matches!(kind, monitors::PillKind::Reminder | monitors::PillKind::Music | monitors::PillKind::Idle | monitors::PillKind::Timer | monitors::PillKind::Download)
}

pub(super) unsafe fn tick_monitors(now_ms: u64, screen: Screen) {
    if !crate::luna::active() { return; }
    monitors::poll(now_ms, screen != Screen::Free);
}

/// Renders Island Pro collapsed pill or expanded 7-tab dashboard. Returns `true` when handled.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw(
    dc: HDC,
    w: i32,
    h: i32,
    top_pad: i32,
    lh: f32,
    m: Option<&crate::quick::Media>,
    alert: bool,
    phase: f32,
    fonts: &Fonts,
    accent: u32,
) -> bool {
    if !enabled() || alert { return false; }
    let wave_on = crate::luna::media_source::island_wave();
    let playing = m.is_some_and(|x| x.playing);
    if lh > 120.0 {
        ensure_loaded();
        let (tab, shelf_count, pinned) = PRO.with_borrow(|p| (p.tab, p.shelf.len(), p.user_pinned));
        tabs::draw_tab_bar(dc, w, top_pad, tab, shelf_count, pinned, fonts, accent);
        let area = tabs::content_rect(w, expanded_body_h(h), top_pad);
        let snap = monitors::snapshot();
        match tab {
            Tab::Home => {
                let (vol_pct, muted) = VOL.get();
                let out_name = OUTPUT_NAME.with_borrow(Clone::clone);
                tab_home::draw(dc, area, m, phase, vol_pct, muted, &out_name, fonts, accent, snap.lyric_line.as_deref());
            }
            Tab::Clipboard => PRO.with_borrow(|p| tab_clip_shelf::draw_clipboard(dc, area, &p.clip_query, p.focus == 3, p.clip_scroll, fonts, accent)),
            Tab::Shelf => PRO.with_borrow(|p| tab_clip_shelf::draw_shelf(dc, area, &p.shelf, fonts, accent)),
            Tab::Text => PRO.with_borrow(|p| tab_text_note::draw_text_tab(dc, area, &p.text_buf, p.text_toast.as_ref().map(|(s, ok)| (s.as_str(), *ok)), p.focus == 4, fonts, accent)),
            Tab::Note => PRO.with_borrow(|p| tab_text_note::draw_note_tab(dc, area, p.note_tab, &p.notes, &p.note_draft, p.focus, &p.timer, &p.rem_input, &p.reminders, fonts, accent)),
            Tab::Weather => tab_weather_ctrl::draw_weather(dc, area, snap.weather_cfg.as_ref(), snap.weather.as_ref(), PRO.with_borrow(|p| p.weather_weekly), fonts, accent),
            Tab::Controls => {
                let wifi = crate::quick::wifi_radio().unwrap_or(false);
                let bt = crate::quick::bluetooth().unwrap_or(false);
                let dark = !crate::quick::windows_light()[0];
                let br = PRO.with_borrow(|p| p.brightness);
                tab_weather_ctrl::draw_controls(dc, area, wifi, bt, dark, br, &snap, fonts, accent);
            }
        }
        return true;
    }
    if h >= sc(18) {
        let snap = monitors::snapshot();
        let kind = monitors::pick_pill(&snap, now(), playing, crate::luna::media_source::island_idle_pill());
        if kind == monitors::PillKind::Hidden { return false; }
        pill::draw_pill(dc, w, h, top_pad, kind, &snap, m, phase, fonts, accent, wave_on);
        return true;
    }
    false
}

pub(super) unsafe fn handle_click(host: HWND, x: i32, y: i32, double: bool) -> bool {
    if !enabled() { return false; }
    let (lw, lh) = ST.with_borrow(|s| (s.w, s.h));
    let (w, h) = (sc(lw.round() as i32), sc(lh.round() as i32));
    let top_pad = if notch() { sc(NOTCH_EXTRA as i32) } else { 0 };
    if lh > 120.0 {
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        return input::handle_click(host, w, h, top_pad, x, y, shift, double);
    }
    if input::handle_pill_click(w, h, top_pad, x, y) {
        return true;
    }
    false
}

pub(super) unsafe fn handle_wheel(delta: i32) -> bool {
    if !enabled() { return false; }
    PRO.with_borrow_mut(|p| {
        if p.tab != Tab::Clipboard { return false; }
        if delta > 0 { p.clip_scroll = p.clip_scroll.saturating_sub(1); } else { p.clip_scroll = p.clip_scroll.saturating_add(1); }
        ST.with_borrow_mut(|s| s.dirty = true);
        true
    })
}

pub(super) unsafe fn handle_char(ch: char) -> bool {
    if !enabled() { return false; }
    PRO.with_borrow_mut(|p| {
        let target = match p.focus {
            1 => &mut p.note_draft,
            2 => &mut p.rem_input,
            3 => &mut p.clip_query,
            4 => &mut p.text_buf,
            _ => return false,
        };
        if ch == '\u{8}' {
            target.pop();
        } else if ch == '\r' || ch == '\n' {
            if p.focus == 4 { target.push('\n'); }
        } else if !ch.is_control() {
            target.push(ch);
        }
        ST.with_borrow_mut(|s| s.dirty = true);
        true
    })
}

pub(super) fn step_springs(w: f32, h: f32, vw: f32, vh: f32, tw: f32, th: f32, dt: f32, animate: bool) -> (f32, f32, f32, f32, bool) {
    let do_anim = animate && crate::luna::media_source::widget_animations();
    PRO.with_borrow_mut(|p| {
        p.springs.w.pos = w;
        p.springs.h.pos = h;
        p.springs.w.vel = vw;
        p.springs.h.vel = vh;
        let moving = p.springs.step(tw, th, dt, do_anim);
        (p.springs.w.pos, p.springs.h.pos, p.springs.w.vel, p.springs.h.vel, moving)
    })
}

pub(super) fn wave_animating(playing: bool) -> bool {
    if !enabled() || !crate::luna::media_source::island_wave() { return false; }
    let snap = monitors::snapshot();
    playing || viz::has_droplets() || snap.reminder.is_some() || snap.timer.is_some() || snap.obs_rec
}

pub(super) unsafe fn on_msg(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32);
            if handle_click(h, x, y, msg == WM_LBUTTONDBLCLK) {
                ST.with_borrow_mut(|s| (s.dirty, s.moved) = (true, now()));
                SetTimer(h, TIMER, FRAME_MS, None);
                return Some(0);
            }
            None
        }
        WM_MOUSEWHEEL if handle_wheel((wp >> 16) as i16 as i32) => {
            SetTimer(h, TIMER, FRAME_MS, None);
            Some(0)
        }
        WM_CHAR if handle_char(char::from_u32(wp as u32).unwrap_or('\0')) => {
            SetTimer(h, TIMER, FRAME_MS, None);
            Some(0)
        }
        _ => None,
    }
}

pub(super) fn on_hide(host: HWND) {
    unsafe { drop::unregister(host); }
    PRO.with_borrow_mut(|p| p.focus = 0);
}
