//! Per-widget `Spring1D` animation state with zero-idle-CPU timer control and ~30fps karaoke sweep.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, time::Instant};
use winrust_common::{luna::{anim::Spring1D, media_prefs}, motion};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{KillTimer, SetTimer}};
use super::super::data::photo_cache::CachedPhoto;

pub(super) const ANIM_TIMER_ID: usize = 8;
const SPRING_INTERVAL_MS: u32 = 16;
const KARAOKE_INTERVAL_MS: u32 = 33;
const EPS: f32 = 0.008;

#[derive(Clone, Default)]
pub(crate) struct AnimSnapshot {
    pub hover_t: f32,
    #[allow(dead_code)]
    pub press_t: f32,
    #[allow(dead_code)]
    pub fade_in: f32,
    pub cover_alpha: f32,
    pub lyrics_scroll_dip: f32,
    pub timer_frac: f32,
    #[allow(dead_code)]
    pub stack_slide: f32,
    pub prev_cover: Option<CachedPhoto>,
}

struct WidgetAnim {
    card_hover: Spring1D,
    press_depth: Spring1D,
    fade_in: Spring1D,
    cover_fade: Spring1D,
    lyrics_scroll_dip: Spring1D,
    timer_frac: Spring1D,
    stack_slide: Spring1D,
    last_cover_key: String,
    prev_cover: Option<CachedPhoto>,
    last_cover: Option<CachedPhoto>,
    karaoke_playing: bool,
    timer_ms: u32,
    last_step: Option<Instant>,
}

impl WidgetAnim {
    fn new(instant: bool) -> Self {
        let mut fade_in = Spring1D::new(if instant { 1.0 } else { 0.0 });
        fade_in.set_target(1.0);
        Self {
            card_hover: Spring1D::new(0.0),
            press_depth: Spring1D::new(0.0),
            fade_in,
            cover_fade: Spring1D::new(1.0),
            lyrics_scroll_dip: Spring1D::new(0.0),
            timer_frac: Spring1D::new(1.0),
            stack_slide: Spring1D::new(0.0),
            last_cover_key: String::new(),
            prev_cover: None,
            last_cover: None,
            karaoke_playing: false,
            timer_ms: 0,
            last_step: None,
        }
    }

    fn snap_all(&mut self) {
        self.card_hover.snap(self.card_hover.target);
        self.press_depth.snap(self.press_depth.target);
        self.fade_in.snap(1.0);
        self.cover_fade.snap(1.0);
        self.prev_cover = None;
        self.lyrics_scroll_dip.snap(0.0);
        self.timer_frac.snap(self.timer_frac.target);
        self.stack_slide.snap(0.0);
    }

    fn all_settled(&self) -> bool {
        self.card_hover.is_settled(EPS)
            && self.press_depth.is_settled(EPS)
            && self.fade_in.is_settled(EPS)
            && self.cover_fade.is_settled(EPS)
            && self.lyrics_scroll_dip.is_settled(0.15)
            && self.timer_frac.is_settled(0.002)
            && self.stack_slide.is_settled(0.01)
    }

    fn desired_interval(&self) -> u32 {
        if !self.all_settled() { SPRING_INTERVAL_MS }
        else if self.karaoke_playing { KARAOKE_INTERVAL_MS }
        else { 0 }
    }

    fn step(&mut self, dt_s: f32) -> bool {
        let before = (
            self.card_hover.pos, self.press_depth.pos, self.fade_in.pos,
            self.cover_fade.pos, self.lyrics_scroll_dip.pos, self.timer_frac.pos, self.stack_slide.pos,
        );
        self.card_hover.step(dt_s, 16.0);
        self.press_depth.step(dt_s, 24.0);
        self.fade_in.step(dt_s, 11.0);
        self.cover_fade.step(dt_s, 22.0); // ~140 ms cover crossfade
        self.lyrics_scroll_dip.step(dt_s, 13.0);
        self.timer_frac.step(dt_s, 11.0);
        self.stack_slide.step(dt_s, 15.0);
        if self.cover_fade.is_settled(EPS) && self.cover_fade.target >= 0.99 {
            self.prev_cover = None;
        }
        let after = (
            self.card_hover.pos, self.press_depth.pos, self.fade_in.pos,
            self.cover_fade.pos, self.lyrics_scroll_dip.pos, self.timer_frac.pos, self.stack_slide.pos,
        );
        (before.0 - after.0).abs() > 1e-3
            || (before.1 - after.1).abs() > 1e-3
            || (before.2 - after.2).abs() > 1e-3
            || (before.3 - after.3).abs() > 1e-3
            || (before.4 - after.4).abs() > 0.05
            || (before.5 - after.5).abs() > 1e-3
            || (before.6 - after.6).abs() > 1e-3
    }

    fn to_snapshot(&self) -> AnimSnapshot {
        AnimSnapshot {
            hover_t: self.card_hover.pos.clamp(0.0, 1.0),
            press_t: self.press_depth.pos.clamp(0.0, 1.0),
            fade_in: self.fade_in.pos.clamp(0.0, 1.0),
            cover_alpha: self.cover_fade.pos.clamp(0.0, 1.0),
            lyrics_scroll_dip: self.lyrics_scroll_dip.pos,
            timer_frac: self.timer_frac.pos.clamp(0.0, 1.0),
            stack_slide: self.stack_slide.pos.clamp(-1.0, 1.0),
            prev_cover: self.prev_cover.clone(),
        }
    }
}

thread_local! {
    static ANIMS: RefCell<HashMap<String, WidgetAnim>> = RefCell::new(HashMap::new());
}

pub(crate) fn anim_enabled() -> bool {
    motion::enabled() && media_prefs::load_media_prefs().widget_animations
}

unsafe fn sync_timer(hwnd: HWND, wa: &mut WidgetAnim) {
    let want = if anim_enabled() { wa.desired_interval() } else if wa.karaoke_playing { KARAOKE_INTERVAL_MS } else { 0 };
    if want == wa.timer_ms { return; }
    if want == 0 {
        if !hwnd.is_null() { KillTimer(hwnd, ANIM_TIMER_ID); }
        wa.timer_ms = 0;
        wa.last_step = None;
    } else if !hwnd.is_null() {
        SetTimer(hwnd, ANIM_TIMER_ID, want, None);
        wa.timer_ms = want;
        if wa.last_step.is_none() { wa.last_step = Some(Instant::now()); }
    }
}

pub(crate) unsafe fn on_hover(hwnd: HWND, id: &str, hovered: bool) {
    let enabled = anim_enabled();
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(!enabled));
        wa.card_hover.set_target(if hovered { 1.0 } else { 0.0 });
        if !enabled { wa.snap_all(); }
        sync_timer(hwnd, wa);
    });
}

pub(crate) unsafe fn on_press(hwnd: HWND, id: &str, pressed: bool) {
    let enabled = anim_enabled();
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(!enabled));
        wa.press_depth.set_target(if pressed { 1.0 } else { 0.0 });
        if !enabled { wa.snap_all(); }
        sync_timer(hwnd, wa);
    });
}

pub(crate) unsafe fn on_cover(hwnd: HWND, id: &str, track_key: &str, cover: Option<&CachedPhoto>) {
    let enabled = anim_enabled();
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(!enabled));
        if wa.last_cover_key != track_key {
            wa.prev_cover = if enabled { wa.last_cover.clone() } else { None };
            wa.last_cover_key = track_key.to_string();
            wa.last_cover = cover.cloned();
            if enabled { wa.cover_fade.snap(0.0); wa.cover_fade.set_target(1.0); } else { wa.cover_fade.snap(1.0); }
            sync_timer(hwnd, wa);
        } else if wa.last_cover.is_none() && cover.is_some() {
            wa.last_cover = cover.cloned();
        }
    });
}

pub(crate) unsafe fn on_lyrics_line_jump(hwnd: HWND, id: &str, delta_dip: f32) {
    if delta_dip.abs() < 0.5 || !anim_enabled() { return; }
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(false));
        wa.lyrics_scroll_dip.pos = (wa.lyrics_scroll_dip.pos + delta_dip).clamp(-96.0, 96.0);
        wa.lyrics_scroll_dip.set_target(0.0);
        sync_timer(hwnd, wa);
    });
}

pub(crate) unsafe fn on_timer_target(hwnd: HWND, id: &str, frac: f32) {
    let enabled = anim_enabled();
    let f = frac.clamp(0.0, 1.0);
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| {
            let mut a = WidgetAnim::new(!enabled);
            a.timer_frac.snap(f);
            a
        });
        wa.timer_frac.set_target(f);
        if !enabled { wa.timer_frac.snap(f); }
        sync_timer(hwnd, wa);
    });
}

pub(crate) unsafe fn on_stack_step(hwnd: HWND, id: &str, delta: isize) {
    if !anim_enabled() { return; }
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(false));
        wa.stack_slide.snap(if delta >= 0 { 1.0 } else { -1.0 });
        wa.stack_slide.set_target(0.0);
        sync_timer(hwnd, wa);
    });
}

pub(crate) unsafe fn set_karaoke_playing(hwnd: HWND, id: &str, playing: bool) {
    let enabled = anim_enabled();
    ANIMS.with_borrow_mut(|m| {
        let wa = m.entry(id.to_string()).or_insert_with(|| WidgetAnim::new(!enabled));
        wa.karaoke_playing = playing;
        if !enabled { wa.snap_all(); }
        sync_timer(hwnd, wa);
    });
}

/// Steps all springs for `id`; kills the timer immediately once settled and not playing karaoke.
pub(crate) unsafe fn tick(hwnd: HWND, id: &str) -> bool {
    let enabled = anim_enabled();
    let now = Instant::now();
    ANIMS.with_borrow_mut(|m| {
        let Some(wa) = m.get_mut(id) else {
            if !hwnd.is_null() { KillTimer(hwnd, ANIM_TIMER_ID); }
            return false;
        };
        let dt = wa.last_step.map_or(0.016, |t| now.saturating_duration_since(t).as_secs_f32().clamp(0.001, 0.05));
        wa.last_step = Some(now);
        let moved = if enabled { wa.step(dt) } else { wa.snap_all(); false };
        let redraw = moved || wa.karaoke_playing;
        sync_timer(hwnd, wa);
        redraw
    })
}

pub(crate) fn snapshot(id: &str) -> AnimSnapshot {
    ANIMS.with_borrow(|m| m.get(id).map(WidgetAnim::to_snapshot).unwrap_or_else(|| AnimSnapshot { fade_in: 1.0, cover_alpha: 1.0, timer_frac: 1.0, ..Default::default() }))
}

pub(crate) fn remove_widget(id: &str) {
    ANIMS.with_borrow_mut(|m| { m.remove(id); });
}
