//! Input routing for Island Pro dashboard and collapsed reminder pills.

use super::super::*;
use super::input_actions;
use super::pill::{self, PillBtn};
use super::tab_clip_shelf::{self, ClipHit, ShelfHit};
use super::tab_home::{self, HomeHit};
use super::tab_text_note::{self, NoteHit, TextHit};
use super::tabs::{self, Tab, TopHit};
use super::{PRO, add_shelf_items, drop, monitors};
use winrust_common::luna::{
    island_state::{self, DEFAULT_SNOOZE_MS, ShelfItem, TimerHudSnapshot},
    store::{self, NoteItem},
};

fn note_id(tab: usize) -> &'static str {
    match tab { 0 => "notes-main", 1 => "notes-second", _ => "notes-tasks" }
}

pub(super) unsafe fn handle_pill_click(w: i32, h: i32, top_pad: i32, x: i32, y: i32) -> bool {
    let snap = monitors::snapshot();
    let kind = monitors::pick_pill(&snap, now(), media().is_some_and(|m| m.playing), crate::luna::media_source::island_idle_pill());
    for (r, b) in pill::pill_buttons(kind, w, h, top_pad) {
        if !hit(&r, x, y) { continue; }
        let Some(ref rem) = snap.reminder else { return false };
        match b {
            PillBtn::RemSnooze => { let _ = island_state::snooze_reminder(&rem.id, DEFAULT_SNOOZE_MS); }
            PillBtn::RemDone => { let _ = island_state::dismiss_reminder(&rem.id); }
        }
        monitors::refresh_timer_and_reminders();
        ST.with_borrow_mut(|s| s.dirty = true);
        return true;
    }
    false
}

pub(super) unsafe fn handle_click(host: HWND, w: i32, h: i32, top_pad: i32, x: i32, y: i32, shift: bool, double: bool) -> bool {
    for (r, th) in tabs::top_hits(w, top_pad) {
        if !hit(&r, x, y) { continue; }
        match th {
            TopHit::Tab(tab) => {
                PRO.with_borrow_mut(|p| {
                    p.tab = tab;
                    p.focus = 0;
                    if tab == Tab::Shelf { p.shelf = island_state::load_shelf(); }
                    if tab == Tab::Note { load_note_tab(p); p.reminders = island_state::load_reminders(); }
                    if tab == Tab::Weather { monitors::refresh_weather_now(); }
                });
                if tab == Tab::Shelf { drop::ensure_registered(host); }
            }
            TopHit::Pin => {
                PRO.with_borrow_mut(|p| p.user_pinned = !p.user_pinned);
                ST.with_borrow_mut(|s| s.pinned = PRO.with_borrow(|p| p.user_pinned));
            }
            TopHit::Settings => {
                ST.with_borrow_mut(State::fold);
                crate::settings::bar_settings();
            }
        }
        ST.with_borrow_mut(|s| s.dirty = true);
        return true;
    }

    let area = tabs::content_rect(w, super::expanded_body_h(h), top_pad);
    let tab = PRO.with_borrow(|p| p.tab);
    match tab {
        Tab::Home => click_home(host, area, x, y),
        Tab::Clipboard => click_clip(host, area, x, y, shift),
        Tab::Shelf => click_shelf(host, area, x, y, double),
        Tab::Text => click_text(host, area, x, y),
        Tab::Note => click_note(area, x, y),
        Tab::Weather => input_actions::click_weather(area, x, y),
        Tab::Controls => input_actions::click_controls(area, x, y),
    }
    ST.with_borrow_mut(|s| s.dirty = true);
    true
}

unsafe fn click_home(host: HWND, area: RECT, x: i32, y: i32) {
    for (r, h) in tab_home::hits(area) {
        if !hit(&r, x, y) { continue; }
        match h {
            HomeHit::Seek => crate::quick::seek(((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0)),
            HomeHit::Prev => crate::quick::media(0),
            HomeHit::Play => crate::quick::media(1),
            HomeHit::Next => crate::quick::media(2),
            HomeHit::Lyrics => luna_lyrics::toggle(),
            HomeHit::Mute => { toggle_mute(); ST.with_borrow_mut(|s| s.vol = None); }
            HomeHit::VolSlider => {
                let pct = (((x - r.left) as f32 / (r.right - r.left).max(1) as f32) * 100.0).round().clamp(0.0, 100.0) as i32;
                crate::set_volume(pct);
                ST.with_borrow_mut(|s| s.vol = None);
            }
            HomeHit::Output => next_output(),
            HomeHit::Dock(i) => input_actions::run_dock(i),
            HomeHit::Action(i) => input_actions::run_action(host, i),
        }
        return;
    }
}

unsafe fn click_clip(_host: HWND, area: RECT, x: i32, y: i32, shift: bool) {
    let (query, scroll) = PRO.with_borrow(|p| (p.clip_query.clone(), p.clip_scroll));
    let rows = crate::hist::pro_snapshot(&query);
    for (r, h) in tab_clip_shelf::clip_hits(area, rows.len(), scroll) {
        if !hit(&r, x, y) { continue; }
        match h {
            ClipHit::Search => PRO.with_borrow_mut(|p| p.focus = 3),
            ClipHit::Clear => { crate::hist::pro_clear(); PRO.with_borrow_mut(|p| p.clip_scroll = 0); }
            ClipHit::Pin(i) => if let Some(row) = rows.get(i) { crate::hist::pro_toggle_pin(row.idx); },
            ClipHit::Row(i) => if let Some(row) = rows.get(i) {
                let bar = BAR.load(Relaxed) as HWND;
                let _ = crate::hist::pro_apply(bar, row.idx, !shift);
                if !shift { ST.with_borrow_mut(State::fold); }
            },
        }
        return;
    }
}

unsafe fn click_shelf(host: HWND, area: RECT, x: i32, y: i32, double: bool) {
    let items = PRO.with_borrow(|p| p.shelf.clone());
    for (r, h) in tab_clip_shelf::shelf_hits(area, items.len()) {
        if !hit(&r, x, y) { continue; }
        match h {
            ShelfHit::Dropzone => {
                if let Some(txt) = crate::hist::get_text_capped(host, 2048) {
                    let p = txt.trim().trim_matches('"');
                    if std::path::Path::new(p).exists() && island_state::is_safe_shelf_path(p) {
                        add_shelf_items(vec![ShelfItem { path: p.to_string(), added_utc_ms: crate::quick::wall_ms() }]);
                    }
                }
            }
            ShelfHit::DragAll => { let _ = drop::copy_files_to_clipboard(host, &items); }
            ShelfHit::Clear => {
                PRO.with_borrow_mut(|p| p.shelf.clear());
                let _ = island_state::save_shelf(&[]);
            }
            ShelfHit::Remove(i) => {
                PRO.with_borrow_mut(|p| {
                    if i < p.shelf.len() { p.shelf.remove(i); }
                    let _ = island_state::save_shelf(&p.shelf);
                });
            }
            ShelfHit::Card(i) if double => if let Some(it) = items.get(i) { drop::open_path(&it.path); },
            ShelfHit::Card(_) => {}
        }
        return;
    }
}

unsafe fn click_text(host: HWND, area: RECT, x: i32, y: i32) {
    for (r, h) in tab_text_note::text_hits(area) {
        if !hit(&r, x, y) { continue; }
        match h {
            TextHit::Editor => PRO.with_borrow_mut(|p| p.focus = 4),
            TextHit::Paste => {
                if let Some(txt) = crate::hist::get_text_capped(host, 32_768) {
                    PRO.with_borrow_mut(|p| { p.text_buf = txt; p.text_toast = Some(("Pasted ✓".into(), true)); });
                }
            }
            TextHit::Copy => {
                let buf = PRO.with_borrow(|p| p.text_buf.clone());
                if crate::hist::set_text(host, &buf) {
                    PRO.with_borrow_mut(|p| p.text_toast = Some(("Copied ✓".into(), true)));
                }
            }
            TextHit::Tool(i) => {
                PRO.with_borrow_mut(|p| {
                    let (out, ok, msg) = tab_text_note::apply_text_tool(i, &p.text_buf);
                    p.text_buf = out;
                    p.text_toast = Some((msg, ok));
                });
            }
        }
        return;
    }
}

pub(super) fn load_note_tab(p: &mut super::ProState) {
    p.notes = store::load_notes(note_id(p.note_tab)).unwrap_or_default();
}

unsafe fn click_note(area: RECT, x: i32, y: i32) {
    let rem_len = PRO.with_borrow(|p| p.reminders.iter().filter(|r| !r.done).count());
    for (r, h) in tab_text_note::note_hits(area, rem_len) {
        if !hit(&r, x, y) { continue; }
        match h {
            NoteHit::NoteTab(i) => PRO.with_borrow_mut(|p| { p.note_tab = i; load_note_tab(p); }),
            NoteHit::FmtBullet => PRO.with_borrow_mut(|p| p.note_draft.push_str("• ")),
            NoteHit::FmtCheck => PRO.with_borrow_mut(|p| p.note_draft.push_str("☐ ")),
            NoteHit::AddLine => PRO.with_borrow_mut(|p| {
                let txt = p.note_draft.trim().to_string();
                if !txt.is_empty() {
                    let next_id = p.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                    p.notes.push(NoteItem { id: next_id, done: false, text: txt });
                    p.note_draft.clear();
                    let _ = store::save_notes(note_id(p.note_tab), &p.notes);
                }
            }),
            NoteHit::DelLine => PRO.with_borrow_mut(|p| {
                p.notes.pop();
                let _ = store::save_notes(note_id(p.note_tab), &p.notes);
            }),
            NoteHit::NoteBox => PRO.with_borrow_mut(|p| p.focus = 1),
            NoteHit::TimerPreset(i) => {
                let secs = tab_text_note::TIMER_PRESETS[i] * 60;
                let snap = TimerHudSnapshot { label: "Focus".into(), remain_secs: secs, total_secs: secs, running: false, updated_utc_ms: crate::quick::wall_ms() };
                let _ = island_state::save_timer_hud(&snap);
                PRO.with_borrow_mut(|p| p.timer = snap);
                monitors::refresh_timer_and_reminders();
            }
            NoteHit::TimerToggle => PRO.with_borrow_mut(|p| {
                if p.timer.total_secs == 0 { p.timer.total_secs = 300; p.timer.remain_secs = 300; }
                p.timer.running = !p.timer.running;
                p.timer.updated_utc_ms = crate::quick::wall_ms();
                let _ = island_state::save_timer_hud(&p.timer);
                monitors::refresh_timer_and_reminders();
            }),
            NoteHit::TimerReset => PRO.with_borrow_mut(|p| {
                p.timer.running = false;
                p.timer.remain_secs = p.timer.total_secs;
                let _ = island_state::save_timer_hud(&p.timer);
                monitors::refresh_timer_and_reminders();
            }),
            NoteHit::RemInput => PRO.with_borrow_mut(|p| p.focus = 2),
            NoteHit::RemAdd => PRO.with_borrow_mut(|p| {
                if let Some(item) = island_state::parse_reminder_phrase(&p.rem_input, crate::quick::wall_ms()) {
                    p.reminders.push(item);
                    p.rem_input.clear();
                    let _ = island_state::save_reminders(&p.reminders);
                    monitors::refresh_timer_and_reminders();
                }
            }),
            NoteHit::RemSnooze(i) => PRO.with_borrow_mut(|p| {
                if let Some(id) = p.reminders.iter().filter(|x| !x.done).nth(i).map(|x| x.id.clone()) {
                    let _ = island_state::snooze_reminder(&id, DEFAULT_SNOOZE_MS);
                    p.reminders = island_state::load_reminders();
                    monitors::refresh_timer_and_reminders();
                }
            }),
            NoteHit::RemDone(i) => PRO.with_borrow_mut(|p| {
                if let Some(id) = p.reminders.iter().filter(|x| !x.done).nth(i).map(|x| x.id.clone()) {
                    let _ = island_state::dismiss_reminder(&id);
                    p.reminders = island_state::load_reminders();
                    monitors::refresh_timer_and_reminders();
                }
            }),
        }
        return;
    }
}
