//! Shared runtime state, hit-target definitions, debounced notes saving, and timer persistence (B07–B09).
use std::{cell::RefCell, collections::HashMap, time::{Duration, Instant}};
use winrust_common::luna::{
    builder::LayerAction,
    island_state::{self, TimerHudSnapshot},
    store::{TimerState, load_timers, save_timers},
};
use windows_sys::Win32::Foundation::RECT;
use super::{super::data::{calendar, weather}, state_notes::NoteState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HitAction {
    NoteToggle(u64),
    NoteEdit(u64),
    NoteDelete(u64),
    NoteAdd,
    NoteRetry,
    NoteFocusInput,
    TimerToggle,
    TimerReset,
    TimerPreset(u32),
    TimerRepeat,
    CalPrev,
    CalNext,
    CalHome,
    WeatherSetup,
    WeatherRetry,
    WeatherTab(u8),
    PageSwitch(u8),
    PhotoPick,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeek,
    MediaOpenSource,
    LyricsImport,
    LyricsSourceToggle,
    LyricsSeek(i64),
    LyricsResumeAuto,
    StackStep(isize),
    StackSelect(String),
    CustomAction(LayerAction),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LyricsScroll {
    pub manual_offset: i32,
    pub manual_until: Option<Instant>,
}

const LYRICS_PAUSE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) struct HitRegion {
    pub rect: RECT,
    pub action: HitAction,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HitVisual {
    pub hover_t: f32,
    pub pressed: bool,
    pub focused: bool,
}

pub(crate) fn pt_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// Formats remaining milliseconds as `MM:SS` or `HH:MM:SS`, rounding UP so `1 ms` displays `00:01` (B08).
pub(crate) fn format_remaining_ceil(ms: u64) -> String {
    let total_secs = ms.div_ceil(1000);
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub(crate) struct CalendarState {
    pub viewed: (i32, u8),
    pub last_today: (i32, u8, u8),
    pub monday_first: bool,
}

pub(crate) struct WidgetState {
    pub notes: HashMap<String, NoteState>,
    pub timers: HashMap<String, TimerState>,
    pub timers_loaded: bool,
    pub calendar: CalendarState,
    pub hits: HashMap<String, Vec<HitRegion>>,
    pub note_input_rects: HashMap<String, RECT>,
    pub note_row_rects: HashMap<String, Vec<(u64, RECT)>>,
    pub stack_rects: HashMap<String, RECT>,
    pub lyrics_scroll: HashMap<String, LyricsScroll>,
    pub weather_tabs: HashMap<String, u8>,
    pub last_lyric_line: HashMap<String, Option<usize>>,
    pub active_page: u8,
    pub compact: bool,
}

impl WidgetState {
    fn new() -> Self {
        let today = calendar::today_ymd();
        Self {
            notes: HashMap::new(),
            timers: HashMap::new(),
            timers_loaded: false,
            calendar: CalendarState {
                viewed: (today.0, today.1),
                last_today: today,
                monday_first: calendar::locale_monday_first(),
            },
            hits: HashMap::new(),
            note_input_rects: HashMap::new(),
            note_row_rects: HashMap::new(),
            stack_rects: HashMap::new(),
            lyrics_scroll: HashMap::new(),
            weather_tabs: HashMap::new(),
            last_lyric_line: HashMap::new(),
            active_page: 0,
            compact: false,
        }
    }

    pub(crate) fn lyrics_offset(&self, id: &str, now: Instant) -> i32 {
        self.lyrics_scroll.get(id).filter(|s| s.manual_until.is_some_and(|u| u > now)).map_or(0, |s| s.manual_offset)
    }

    pub(crate) fn set_lyrics_scroll(&mut self, id: &str, offset: i32) {
        if offset == 0 { self.lyrics_scroll.remove(id); return; }
        self.lyrics_scroll.insert(id.to_string(), LyricsScroll { manual_offset: offset, manual_until: Some(Instant::now() + LYRICS_PAUSE) });
    }

    pub(crate) fn expire_lyrics_scrolls(&mut self, now: Instant) -> Vec<String> {
        let gone: Vec<String> = self.lyrics_scroll.iter().filter(|(_, s)| s.manual_until.is_some_and(|u| u <= now)).map(|(k, _)| k.clone()).collect();
        for k in &gone { self.lyrics_scroll.remove(k); }
        gone
    }

    pub(crate) fn ensure_notes(&mut self, content_id: &str) -> &mut NoteState {
        let key = if content_id.is_empty() { "notes-main" } else { content_id };
        let entry = self.notes.entry(key.to_string()).or_default();
        entry.load_with(key, None);
        entry
    }
    pub(crate) fn add_note(&mut self, content_id: &str, text: &str) -> bool { self.ensure_notes(content_id).add(text) }
    pub(crate) fn toggle_note(&mut self, content_id: &str, item_id: u64) -> bool { self.ensure_notes(content_id).toggle(item_id) }
    pub(crate) fn edit_note(&mut self, content_id: &str, item_id: u64, text: &str) -> bool { self.ensure_notes(content_id).edit(item_id, text) }
    pub(crate) fn delete_note(&mut self, content_id: &str, item_id: u64) -> bool { self.ensure_notes(content_id).delete(item_id) }
    pub(crate) fn note_item_text(&mut self, content_id: &str, item_id: u64) -> Option<String> {
        self.ensure_notes(content_id).items.iter().find(|i| i.id == item_id).map(|i| i.text.clone())
    }

    pub(crate) fn flush_due_notes(&mut self, force_id: Option<&str>) -> Vec<String> {
        let mut changed = Vec::new();
        let now = Instant::now();
        for (id, ns) in &mut self.notes {
            let force = force_id == Some(id.as_str());
            if ns.flush(id, force, now) { changed.push(id.clone()); }
        }
        changed
    }

    pub(crate) fn ensure_timers_loaded(&mut self) {
        if self.timers_loaded { return; }
        if let Ok(list) = load_timers() {
            for t in list { self.timers.insert(t.id.clone(), t); }
        }
        self.timers_loaded = true;
    }

    pub(crate) fn timer_mut(&mut self, content_id: &str) -> &mut TimerState {
        self.ensure_timers_loaded();
        let key = if content_id.is_empty() { "timer-main" } else { content_id };
        self.timers.entry(key.to_string()).or_insert_with(|| TimerState {
            id: key.to_string(),
            duration_secs: 25 * 60,
            remaining_ms: 25 * 60 * 1000,
            running: false,
            deadline_utc_ms: 0,
            run_id: 0,
            notified_run_id: 0,
        })
    }

    pub(crate) fn persist_timers(&self) {
        let list: Vec<TimerState> = self.timers.values().cloned().collect();
        let _ = save_timers(&list);
        self.publish_timer_hud();
    }

    pub(crate) fn publish_timer_hud(&self) {
        let now = weather::now_utc_ms();
        let primary = self.timers.values().find(|t| t.running)
            .or_else(|| self.timers.get("timer-main"))
            .or_else(|| self.timers.values().next());
        let Some(t) = primary else { return; };
        let snap = TimerHudSnapshot {
            label: if t.id == "timer-main" { "Timer".into() } else { t.id.clone() },
            remain_secs: t.effective_remaining_ms(now).div_ceil(1000),
            total_secs: t.duration_secs as u64,
            running: t.running,
            updated_utc_ms: now,
        };
        let _ = island_state::save_timer_hud(&snap);
    }

    pub(crate) fn timer_toggle(&mut self, content_id: &str) {
        let now = weather::now_utc_ms();
        let t = self.timer_mut(content_id);
        if t.running {
            t.remaining_ms = t.effective_remaining_ms(now);
            t.running = false;
        } else {
            let rem = if t.remaining_ms == 0 { t.duration_secs as u64 * 1000 } else { t.remaining_ms };
            t.remaining_ms = rem;
            t.deadline_utc_ms = now.saturating_add(rem);
            t.run_id = t.run_id.saturating_add(1);
            t.running = true;
        }
        self.persist_timers();
    }

    pub(crate) fn timer_reset(&mut self, content_id: &str) {
        let t = self.timer_mut(content_id);
        t.running = false;
        t.remaining_ms = t.duration_secs as u64 * 1000;
        t.deadline_utc_ms = 0;
        self.persist_timers();
    }

    pub(crate) fn timer_set_preset(&mut self, content_id: &str, secs: u32) {
        let t = self.timer_mut(content_id);
        t.duration_secs = secs.max(60);
        t.running = false;
        t.remaining_ms = t.duration_secs as u64 * 1000;
        t.deadline_utc_ms = 0;
        self.persist_timers();
    }

    pub(crate) fn timer_repeat(&mut self, content_id: &str) {
        let now = weather::now_utc_ms();
        let t = self.timer_mut(content_id);
        let full = t.duration_secs as u64 * 1000;
        t.remaining_ms = full;
        t.deadline_utc_ms = now.saturating_add(full);
        t.run_id = t.run_id.saturating_add(1);
        t.running = true;
        self.persist_timers();
    }

    pub(crate) fn check_due_timers(&mut self, now_utc_ms: u64) -> Vec<(String, u64)> {
        self.ensure_timers_loaded();
        let mut fired = Vec::new();
        for (id, t) in &mut self.timers {
            if let Some(run_id) = t.take_due_notification(now_utc_ms) {
                fired.push((id.clone(), run_id));
            }
        }
        if !fired.is_empty() { self.persist_timers(); }
        fired
    }

    pub(crate) fn sync_today(&mut self) -> bool {
        let today = calendar::today_ymd();
        if today != self.calendar.last_today {
            self.calendar.viewed = calendar::rollover_viewed_month(self.calendar.viewed, self.calendar.last_today, today);
            self.calendar.last_today = today;
            return true;
        }
        false
    }
}

thread_local! {
    pub(crate) static STATE: RefCell<WidgetState> = RefCell::new(WidgetState::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_remaining_uses_ceiling_seconds() {
        assert_eq!(format_remaining_ceil(0), "00:00");
        assert_eq!(format_remaining_ceil(1), "00:01");
        assert_eq!(format_remaining_ceil(1_000), "00:01");
        assert_eq!(format_remaining_ceil(1_001), "00:02");
        assert_eq!(format_remaining_ceil(60_000), "01:00");
        assert_eq!(format_remaining_ceil(3_600_001), "01:00:01");
    }
}
