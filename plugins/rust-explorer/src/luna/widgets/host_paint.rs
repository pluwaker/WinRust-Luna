//! Per-widget layered painting and normal-mode `HitAction` dispatch.
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::{
    luna::{self, CMD_MEDIA_NEXT, CMD_MEDIA_OPEN_SOURCE, CMD_MEDIA_PLAY_PAUSE, CMD_MEDIA_PREV, CMD_MEDIA_SEEK, StackSelect, WidgetKind, builder::LayerAction, lyrics::{self, LyricsData, LyricsSource}, stacks, tokens},
    t,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{DT_CENTER, DT_SINGLELINE, DT_VCENTER},
    UI::WindowsAndMessaging::IsWindow,
};

use super::{
    super::data::{calendar, media, sysmon, weather},
    host::{HOST, set_active_page, sync},
    host_anim,
    host_counters,
    host_input,
    host_notes::{self, NoteEditTarget},
    host_tip, render_a, render_b, render_lyrics, render_m5, render_media, render_notes, render_weather,
    state::{HitAction, HitRegion, STATE, format_remaining_ceil},
    surface::{Canvas, Palette},
};

pub(super) unsafe fn find_info(hwnd: HWND) -> Option<(String, WidgetKind, String, u32, String)> {
    HOST.with_borrow(|h| {
        let (id, w) = h.wins.iter().find(|(_, w)| w.hwnd == hwnd)?;
        let pid = h.profile.as_ref().map(|p| p.profile_id.clone()).unwrap_or_default();
        Some((id.clone(), w.inst.kind, w.inst.content_id.clone(), w.dpi, pid))
    })
}

pub(super) unsafe fn paint_widget(id: &str) {
    let ctx = HOST.with_borrow(|h| {
        let win = h.wins.get(id)?;
        let prof = h.profile.as_ref()?;
        let grp = stacks::stack_of(&prof.stacks, id).cloned();
        Some((win.hwnd, win.inst.clone(), win.rect, win.dpi, prof.profile_id.clone(), h.edit.clone(), h.hidden_for_fs, grp))
    });
    let Some((hwnd, inst, r, dpi, profile_id, edit, hidden, stack_grp)) = ctx else { return; };
    if hidden || hwnd.is_null() || IsWindow(hwnd) == 0 { return; }
    let (w, h_px) = ((r[2] - r[0]).max(1), (r[3] - r[1]).max(1));
    let Some(mut c) = Canvas::new(w, h_px, dpi) else { return; };
    c.set_screen_pos(r[0], r[1]);
    let pal = Palette::from_profile(&profile_id);
    let compact_sw = STATE.with_borrow(|s| if s.compact { Some(1 - (s.active_page % 2)) } else { None });
    let vis = |idx: usize| host_input::visual_for(id, idx);
    let mut hits = Vec::new();
    let mut note_input: Option<RECT> = None;
    let mut note_rows: Vec<(u64, RECT)> = Vec::new();

    match inst.kind {
        WidgetKind::Photo => {
            hits = render_a::render_photo(&c, &pal, &inst, vis);
            if inst.id == "angel" {
                if let Some(target_page) = compact_sw {
                    let sw = RECT { left: w - c.px(66), top: c.px(12), right: w - c.px(12), bottom: c.px(34) };
                    c.fill_round_rect(sw.left as f32, sw.top as f32, (sw.right - sw.left) as f32, (sw.bottom - sw.top) as f32, c.px(8) as f32, tokens::argb(tokens::CARD_BG, 210));
                    c.draw_text(t!("Заметки", "Notes", tw: "筆記"), sw, c.px(10), 500, pal.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    hits.push(HitRegion { rect: sw, action: HitAction::PageSwitch(target_page) });
                }
            }
        }
        WidgetKind::Notes => {
            let editing = host_notes::active_target(id);
            let hov = host_input::hovered_action(id);
            let (nh, ir, rows) = STATE.with_borrow_mut(|s| {
                let ns = s.ensure_notes(&inst.content_id);
                render_notes::render_notes(&c, &pal, &inst, ns, compact_sw, editing, hov.as_ref(), vis)
            });
            hits = nh;
            note_input = Some(ir);
            note_rows = rows;
        }
        WidgetKind::CpuMemory => {
            render_a::render_cpu_memory(&c, &pal, &inst);
            let snap = sysmon::snapshot();
            host_tip::set_tooltip(hwnd, &format!("{:.1} / {:.1} GiB", snap.mem_avail_gib, snap.mem_total_gib));
        }
        WidgetKind::Timer => {
            let hov = host_input::is_card_hovered(id);
            hits = STATE.with_borrow_mut(|s| {
                let t = s.timer_mut(&inst.content_id).clone();
                let rem = t.effective_remaining_ms(weather::now_utc_ms());
                let frac = (rem as f32 / (t.duration_secs as u64 * 1000).max(1) as f32).clamp(0.0, 1.0);
                host_anim::on_timer_target(hwnd, id, frac);
                let anim = host_anim::snapshot(id);
                render_a::render_timer_with_frac(&c, &pal, &inst, &t, anim.timer_frac, hov, vis)
            });
        }
        WidgetKind::Month => {
            let hov = host_input::is_card_hovered(id);
            hits = STATE.with_borrow(|s| render_b::render_month(&c, &pal, &inst, &s.calendar, hov, vis));
        }
        WidgetKind::Forecast => {
            let tab = STATE.with_borrow(|s| s.weather_tabs.get(id).copied().unwrap_or(0));
            hits = render_weather::render_forecast(&c, &pal, &inst, tab, vis);
        }
        WidgetKind::Clock => render_b::render_clock(&c, &pal),
        WidgetKind::AnalogClock => render_b::render_analog_clock(&c, &pal),
        WidgetKind::NowPlaying | WidgetKind::RecordPlayer => {
            media::ensure_loaded();
            let snap = media::snapshot();
            let pos = media::current_pos_ms();
            let art_px = if inst.kind == WidgetKind::NowPlaying { c.px(124).max(48) } else { c.px(84).max(40) } as u32;
            let cover = media::current_cover(art_px, art_px);
            let tkey = snap.as_ref().map(|m| m.track_key.as_str()).unwrap_or("");
            host_anim::on_cover(hwnd, id, tkey, cover.as_ref());
            let anim = host_anim::snapshot(id);
            let seek = host_input::seek_override(id);
            hits = if inst.kind == WidgetKind::NowPlaying {
                render_media::render_now_playing_anim(&c, &pal, &inst, snap.as_ref(), pos, cover.as_ref(), anim.prev_cover.as_ref(), anim.cover_alpha, seek, anim.hover_t, vis)
            } else {
                render_media::render_record_player(&c, &pal, &inst, snap.as_ref(), pos, cover.as_ref(), seek, vis)
            };
        }
        WidgetKind::Lyrics => {
            media::ensure_loaded();
            let snap = media::snapshot();
            let status = media::lyrics_status();
            let source = media::lyrics_source();
            let cov_px = c.px(36).max(24) as u32;
            let cover = media::current_cover(cov_px, cov_px);
            let hov = host_input::is_card_hovered(id);
            let pos_ms = media::current_pos_ms();
            let len_ms = snap.as_ref().map_or(0, |s| s.len_ms);
            let playing = snap.as_ref().is_some_and(|s| s.playing) && matches!(status, media::LyricsStatus::Found { data: LyricsData::Synced(_), .. });
            host_anim::set_karaoke_playing(hwnd, id, playing);
            if let media::LyricsStatus::Found { data: LyricsData::Synced(lines), .. } = &status {
                let cur = lyrics::active_line_index(lines, pos_ms);
                let prev = STATE.with_borrow_mut(|s| s.last_lyric_line.insert(id.to_string(), cur).flatten());
                if let (Some(p), Some(n)) = (prev, cur) {
                    if p != n {
                        let delta_dip = (n as i32 - p as i32).clamp(-3, 3) as f32 * render_lyrics::LINE_H_SYNCED as f32;
                        host_anim::on_lyrics_line_jump(hwnd, id, delta_dip);
                    }
                }
            }
            let anim = host_anim::snapshot(id);
            let scroll = STATE.with_borrow(|s| s.lyrics_offset(id, std::time::Instant::now()));
            hits = render_lyrics::render_lyrics_karaoke(&c, &pal, &inst, snap.as_ref(), pos_ms, len_ms, &status, source, scroll, anim.lyrics_scroll_dip, cover.as_ref(), hov, vis);
        }
        WidgetKind::Cover => {
            media::ensure_loaded();
            let snap = media::snapshot();
            let sz = w.max(h_px).max(64) as u32;
            let cover = media::current_cover(sz, sz);
            hits = render_m5::render_cover(&c, &pal, &inst, snap.as_ref(), cover.as_ref());
        }
        WidgetKind::Spectrum => render_m5::render_spectrum(&c, &pal, &inst),
        WidgetKind::Custom => {
            media::ensure_loaded();
            let snap = media::snapshot();
            let sys = sysmon::snapshot();
            let timer_rem = STATE.with_borrow_mut(|s| {
                let rem = s.timer_mut("timer-main").effective_remaining_ms(weather::now_utc_ms());
                format_remaining_ceil(rem)
            });
            let temp = weather::snapshot().1.map(|w| w.temp_c as f64);
            hits = render_m5::render_custom(&c, &pal, &inst, snap.as_ref(), &sys, &timer_rem, temp);
        }
        WidgetKind::Event => render_m5::render_event(&c, &pal, &inst),
        WidgetKind::Devices => render_m5::render_devices(&c, &pal, &inst),
    }

    let stack_rect = stack_grp.as_ref().and_then(|g| super::host_stack::draw_stack_indicator(&c, &pal, g, &mut hits));
    if let Some(ov) = edit.as_ref() {
        let sel = ov.selected_id.as_deref() == Some(id);
        c.draw_edit_overlay(&pal, sel, sel && ov.forbidden);
    }
    c.commit(hwnd);
    host_counters::record_painted(id);
    STATE.with_borrow_mut(|s| {
        s.hits.insert(id.to_string(), hits);
        if let Some(sr) = stack_rect { s.stack_rects.insert(id.to_string(), sr); } else { s.stack_rects.remove(id); }
        if let Some(ir) = note_input { s.note_input_rects.insert(id.to_string(), ir); }
        if inst.kind == WidgetKind::Notes { s.note_row_rects.insert(id.to_string(), note_rows); }
    });
}

pub(super) unsafe fn handle_hit(hwnd: HWND, id: &str, action: HitAction) {
    let Some((_, _, cid, dpi, profile_id)) = find_info(hwnd) else { return; };
    match action {
        HitAction::NoteToggle(item_id) => { STATE.with_borrow_mut(|s| { s.toggle_note(&cid, item_id); }); paint_widget(id); }
        HitAction::NoteDelete(item_id) => {
            if host_notes::active_target(id) == Some(NoteEditTarget::Item(item_id)) { host_notes::close_edit(false); }
            STATE.with_borrow_mut(|s| { s.delete_note(&cid, item_id); });
            paint_widget(id);
        }
        HitAction::NoteEdit(item_id) => {
            let row_r = STATE.with_borrow(|s| s.note_row_rects.get(id).and_then(|rows| rows.iter().find(|(i, _)| *i == item_id).map(|(_, r)| *r)));
            let txt = STATE.with_borrow_mut(|s| s.note_item_text(&cid, item_id));
            if let (Some(r), Some(t)) = (row_r, txt) {
                host_notes::open_edit(hwnd, id, &cid, &profile_id, NoteEditTarget::Item(item_id), r, &t, dpi);
            }
        }
        HitAction::NoteFocusInput => {
            if let Some(ir) = STATE.with_borrow(|s| s.note_input_rects.get(id).copied()) {
                host_notes::open_edit(hwnd, id, &cid, &profile_id, NoteEditTarget::QuickAdd, ir, "", dpi);
            }
        }
        HitAction::NoteAdd => {
            if let Some(ir) = STATE.with_borrow(|s| s.note_input_rects.get(id).copied()) {
                host_notes::on_add_button(hwnd, id, &cid, &profile_id, ir, dpi);
            }
        }
        HitAction::NoteRetry => { STATE.with_borrow_mut(|s| { s.flush_due_notes(Some(if cid.is_empty() { "notes-main" } else { &cid })); }); paint_widget(id); }
        HitAction::TimerToggle => { STATE.with_borrow_mut(|s| s.timer_toggle(&cid)); paint_widget(id); }
        HitAction::TimerReset => { STATE.with_borrow_mut(|s| s.timer_reset(&cid)); paint_widget(id); }
        HitAction::TimerRepeat => { STATE.with_borrow_mut(|s| s.timer_repeat(&cid)); paint_widget(id); }
        HitAction::TimerPreset(secs) => { STATE.with_borrow_mut(|s| s.timer_set_preset(&cid, secs)); paint_widget(id); }
        HitAction::CalPrev => { STATE.with_borrow_mut(|s| { s.calendar.viewed = calendar::step_month(s.calendar.viewed.0, s.calendar.viewed.1, -1); }); paint_widget(id); }
        HitAction::CalNext => { STATE.with_borrow_mut(|s| { s.calendar.viewed = calendar::step_month(s.calendar.viewed.0, s.calendar.viewed.1, 1); }); paint_widget(id); }
        HitAction::CalHome => { STATE.with_borrow_mut(|s| { let t = s.calendar.last_today; s.calendar.viewed = (t.0, t.1); }); paint_widget(id); }
        HitAction::WeatherSetup => { if let Some(cb) = HOST.with_borrow(|h| h.weather_setup) { cb(hwnd); } }
        HitAction::WeatherRetry => { let _ = weather::poll_and_refresh(true); paint_widget(id); }
        HitAction::WeatherTab(tab) => { STATE.with_borrow_mut(|s| { s.weather_tabs.insert(id.to_string(), tab % 2); }); paint_widget(id); }
        HitAction::PhotoPick => { if let Some(cb) = HOST.with_borrow(|h| h.photo_pick) { cb(hwnd, id); } }
        HitAction::MediaPrev => luna::broadcast_cmd(CMD_MEDIA_PREV),
        HitAction::MediaPlayPause => luna::broadcast_cmd(CMD_MEDIA_PLAY_PAUSE),
        HitAction::MediaNext => luna::broadcast_cmd(CMD_MEDIA_NEXT),
        HitAction::MediaOpenSource => luna::broadcast_cmd(CMD_MEDIA_OPEN_SOURCE),
        HitAction::MediaSeek => {}
        HitAction::LyricsImport => {
            let key = media::active_track_key();
            if let Some(cb) = HOST.with_borrow(|h| h.lyrics_import) { cb(hwnd, &key); }
        }
        HitAction::LyricsSourceToggle => {
            let next = match media::lyrics_source() {
                LyricsSource::LocalOnly => LyricsSource::LocalThenLrclib,
                LyricsSource::LocalThenLrclib => LyricsSource::LocalOnly,
            };
            media::set_lyrics_source(next);
            paint_widget(id);
        }
        HitAction::LyricsSeek(at_ms) => {
            if let Some(s) = media::snapshot().filter(|m| m.can_seek && m.len_ms > 0) {
                if let Some(pm) = render_lyrics::seek_permille(at_ms, s.len_ms) {
                    luna::broadcast_cmd_lp(CMD_MEDIA_SEEK, pm as isize);
                }
            }
        }
        HitAction::LyricsResumeAuto => {
            STATE.with_borrow_mut(|s| s.set_lyrics_scroll(id, 0));
            paint_widget(id);
        }
        HitAction::PageSwitch(page) => {
            set_active_page(page);
            let snapshot = HOST.with_borrow(|h| h.profile.clone().map(|p| (h.desktop_hwnd, p, h.edit.clone())));
            if let Some((desk, prof, ed)) = snapshot { sync(desk, &prof, ed.as_ref()); }
        }
        HitAction::StackStep(delta) => { super::host_stack::apply_stack_select(id, StackSelect::Step(delta)); }
        HitAction::StackSelect(member) => { super::host_stack::apply_stack_select(id, StackSelect::Active(&member)); }
        HitAction::CustomAction(act) => match act {
            LayerAction::None => {}
            LayerAction::MediaPlayPause => luna::broadcast_cmd(CMD_MEDIA_PLAY_PAUSE),
            LayerAction::MediaNext => luna::broadcast_cmd(CMD_MEDIA_NEXT),
            LayerAction::MediaPrev => luna::broadcast_cmd(CMD_MEDIA_PREV),
            LayerAction::TimerToggle => { STATE.with_borrow_mut(|s| s.timer_toggle("timer-main")); paint_widget(id); }
            LayerAction::OpenCalendar => {
                let op = crate::w("open");
                let target = crate::w("timedate.cpl");
                windows_sys::Win32::UI::Shell::ShellExecuteW(hwnd, op.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
            }
        },
    }
}

pub(super) unsafe fn on_mouse_wheel(hwnd: HWND, id: &str, delta: i32, lx: i32, ly: i32) -> bool {
    let step = if delta == 0 { 0 } else if delta.abs() < 120 { if delta > 0 { -1 } else { 1 } } else { -(delta / 120) };
    if step != 0 && super::host_stack::wheel_hits_stack(id, lx, ly) {
        return super::host_stack::apply_stack_select(id, StackSelect::Step(step as isize));
    }
    let Some((_, WidgetKind::Lyrics, ..)) = find_info(hwnd) else { return false; };
    let Some((h_px, dpi)) = HOST.with_borrow(|h| h.wins.get(id).map(|w| (w.rect[3] - w.rect[1], w.dpi))) else { return false; };
    let (len, active, is_synced) = match media::lyrics_status() {
        media::LyricsStatus::Found { data: LyricsData::Synced(lines), .. } => {
            (lines.len(), lyrics::active_line_index(&lines, media::current_pos_ms()), true)
        }
        media::LyricsStatus::Found { data: LyricsData::Plain(lines), .. } => (lines.len(), None, false),
        _ => return false,
    };
    let visible = render_lyrics::lyrics_visible_lines(h_px, dpi, is_synced);
    let now = std::time::Instant::now();
    STATE.with_borrow_mut(|s| {
        let cur = s.lyrics_offset(id, now);
        let next = render_lyrics::clamp_lyrics_offset(len, active, visible, cur + step);
        s.set_lyrics_scroll(id, next);
        next != cur
    })
}
