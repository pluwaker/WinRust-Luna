//! Collapsed OLED Dynamic Island pill rendering for all Island Pro live monitor states.

use super::super::*;
use super::monitors::{MonitorSnapshot, PillKind};
use super::wave::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PillBtn {
    RemSnooze,
    RemDone,
}

/// Logical `(width, height)` for each collapsed pill state.
pub(super) fn pill_dims(kind: PillKind, snap: &MonitorSnapshot) -> (f32, f32) {
    let drop_extra = if crate::luna::media_source::island_wave() { super::viz::DROP_ROOM_DIP } else { 0.0 };
    match kind {
        PillKind::Hidden => (NUB.0, 4.0),
        PillKind::Idle => (210.0, 34.0),
        PillKind::Music if snap.lyric_line.is_some() => (300.0, 44.0 + drop_extra),
        PillKind::Music => (252.0, 44.0 + drop_extra),
        PillKind::Download => (258.0, 40.0),
        PillKind::Timer => (168.0, 40.0),
        PillKind::Reminder => (298.0, 44.0),
        PillKind::Copied => (148.0, 34.0),
        PillKind::Rec => (144.0, 34.0),
        PillKind::Notif => (264.0, 38.0),
        PillKind::Headset => (176.0, 34.0),
        PillKind::Privacy => (146.0, 34.0),
        PillKind::Caps => (152.0, 34.0),
        PillKind::Agent => (232.0, 34.0),
    }
}

fn content_h(kind: PillKind, h: i32, top_pad: i32, wave_on: bool) -> i32 {
    if wave_on && kind == PillKind::Music {
        (h - sc(6 + super::viz::DROP_ROOM_DIP as i32)).max(top_pad + 1)
    } else if wave_on && matches!(kind, PillKind::Timer | PillKind::Reminder) {
        (h - sc(6)).max(top_pad + 1)
    } else {
        h
    }
}

/// Interactive buttons on collapsed pills (currently Reminder `+10 мин` snooze & `✓` dismiss).
pub(super) fn pill_buttons(kind: PillKind, w: i32, h: i32, top_pad: i32) -> Vec<(RECT, PillBtn)> {
    let bh = content_h(kind, h, top_pad, crate::luna::media_source::island_wave());
    if kind != PillKind::Reminder || bh < sc(24) {
        return Vec::new();
    }
    let mid = top_pad + (bh - top_pad) / 2;
    let bh_btn = sc(22);
    let done = RECT { left: w - sc(32), top: mid - bh_btn / 2, right: w - sc(10), bottom: mid + bh_btn / 2 };
    let snooze = RECT { left: done.left - sc(62), top: mid - bh_btn / 2, right: done.left - sc(6), bottom: mid + bh_btn / 2 };
    vec![(snooze, PillBtn::RemSnooze), (done, PillBtn::RemDone)]
}

/// Draws the collapsed OLED pill for `kind`. Wave border is rendered when `wave_on` is true.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_pill(
    dc: HDC,
    w: i32,
    h: i32,
    top_pad: i32,
    kind: PillKind,
    snap: &MonitorSnapshot,
    m: Option<&crate::quick::Media>,
    phase: f32,
    fonts: &Fonts,
    accent: u32,
    wave_on: bool,
) {
    let bh = content_h(kind, h, top_pad, wave_on);
    let mid = top_pad + (bh - top_pad) / 2;
    match kind {
        PillKind::Hidden => {}
        PillKind::Idle => draw_idle(dc, w, h, top_pad, mid, snap, fonts, accent),
        PillKind::Music => {
            if let Some(md) = m {
                draw_music(dc, w, bh, top_pad, mid, md, snap.lyric_line.as_deref(), phase, fonts, accent);
            }
        }
        PillKind::Download => {
            if let Some(ref dl) = snap.download {
                draw_download(dc, w, h, top_pad, mid, dl, fonts, accent);
            }
        }
        PillKind::Timer => {
            if let Some(ref tm) = snap.timer {
                draw_timer(dc, w, bh, top_pad, mid, tm, fonts);
            }
        }
        PillKind::Reminder => {
            if let Some(ref rem) = snap.reminder {
                draw_reminder(dc, w, bh, top_pad, mid, rem, fonts);
            }
        }
        PillKind::Copied => {
            draw_circle(dc, sc(18) as f32, mid as f32, sc(8) as f32, OK_GREEN, 230);
            SelectObject(dc, fonts.small);
            text(dc, "✓", RECT { left: sc(10), top: mid - sc(9), right: sc(26), bottom: mid + sc(9) }, OLED_BG, DT_CENTER);
            SelectObject(dc, fonts.semi);
            let lbl = t!("Скопировано", "Copied", ar: "تم النسخ", ja: "コピー済み", pt: "Copiado", zh: "已复制", es: "Copiado", de: "Kopiert", fr: "Copié", tr: "Kopyalandı", tw: "已複製", uk: "Скопійовано", pl: "Skopiowano");
            text(dc, lbl, RECT { left: sc(32), top: top_pad, right: w - sc(12), bottom: h }, FG_WHITE, DT_LEFT);
        }
        PillKind::Rec => {
            let blink = if ((phase * 2.4).sin()) > -0.2 { 255 } else { 110 };
            draw_circle(dc, sc(16) as f32, mid as f32, sc(4) as f32, WAVE_CRIMSON, blink);
            SelectObject(dc, fonts.semi);
            text(dc, "REC", RECT { left: sc(26), top: top_pad, right: sc(66), bottom: h }, WAVE_CRIMSON, DT_LEFT);
            SelectObject(dc, fonts.small);
            let t_str = format!("{}:{:02}", snap.rec_secs / 60, snap.rec_secs % 60);
            text(dc, &t_str, RECT { left: sc(66), top: top_pad, right: w - sc(14), bottom: h }, FG_WHITE, DT_RIGHT);
        }
        PillKind::Notif => {
            SelectObject(dc, fonts.glyph);
            text(dc, G_BELL, RECT { left: sc(10), top: top_pad, right: sc(32), bottom: h }, SKY_BLUE, DT_CENTER);
            SelectObject(dc, fonts.semi);
            text(dc, &snap.notif_text, RECT { left: sc(34), top: top_pad, right: w - sc(14), bottom: h }, FG_WHITE, DT_LEFT);
        }
        PillKind::Headset => {
            let pct = snap.headset_pct.unwrap_or(0);
            SelectObject(dc, fonts.glyph);
            text(dc, "\u{E7F6}", RECT { left: sc(10), top: top_pad, right: sc(32), bottom: h }, OK_GREEN, DT_CENTER);
            SelectObject(dc, fonts.semi);
            let name = if snap.headset_name.is_empty() { "BT" } else { &snap.headset_name };
            text(dc, name, RECT { left: sc(34), top: top_pad, right: w - sc(48), bottom: h }, FG_WHITE, DT_LEFT);
            SelectObject(dc, fonts.small);
            text(dc, &format!("{pct}%"), RECT { left: w - sc(46), top: top_pad, right: w - sc(12), bottom: h }, OK_GREEN, DT_RIGHT);
        }
        PillKind::Privacy => {
            let mut x = sc(16);
            if snap.mic_in_use {
                draw_circle(dc, x as f32, mid as f32, sc(4) as f32, WAVE_AMBER, 255);
                x += sc(14);
            }
            if snap.cam_in_use {
                draw_circle(dc, x as f32, mid as f32, sc(4) as f32, OK_GREEN, 255);
                x += sc(14);
            }
            SelectObject(dc, fonts.small);
            let label = match (snap.mic_in_use, snap.cam_in_use) {
                (true, true) => t!("Мик. и камера", "Mic & cam", ar: "الميكروفون والكاميرا", ja: "マイクとカメラ", pt: "Mic e câm.", zh: "麦克风与相机", es: "Mic y cám.", de: "Mikro & Kam.", fr: "Micro et cam.", tr: "Mikrofon ve kam.", tw: "麥克風與相機", uk: "Мік. і камера", pl: "Mikr. i kam."),
                (true, false) => t!("Микрофон", "Microphone", ar: "الميكروفون", ja: "マイク", pt: "Microfone", zh: "麦克风", es: "Micrófono", de: "Mikrofon", fr: "Microphone", tr: "Mikrofon", tw: "麥克風", uk: "Мікрофон", pl: "Mikrofon"),
                _ => t!("Камера", "Camera", ar: "الكاميرا", ja: "カメラ", pt: "Câmera", zh: "相机", es: "Cámara", de: "Kamera", fr: "Caméra", tr: "Kamera", tw: "相機", uk: "Камера", pl: "Kamera"),
            };
            text(dc, label, RECT { left: x, top: top_pad, right: w - sc(12), bottom: h }, FG_WHITE, DT_LEFT);
        }
        PillKind::Caps => {
            let badge = RECT { left: sc(10), top: mid - sc(10), right: sc(60), bottom: mid + sc(10) };
            round_fill(dc, badge, CAPS_YELLOW, sc(12) as f32);
            SelectObject(dc, fonts.semi);
            text(dc, "CAPS", badge, OLED_BG, DT_CENTER);
            let lay = if snap.layout.is_empty() { "EN" } else { &snap.layout };
            text(dc, lay, RECT { left: sc(66), top: top_pad, right: w - sc(14), bottom: h }, FG_WHITE, DT_RIGHT);
        }
        PillKind::Agent => {
            draw_circle(dc, sc(16) as f32, mid as f32, sc(4) as f32, WAVE_AMBER, 255);
            SelectObject(dc, fonts.small);
            let line = snap.agent_text.as_deref().unwrap_or("Claude");
            text(dc, line, RECT { left: sc(28), top: top_pad, right: w - sc(12), bottom: h }, FG_WHITE, DT_LEFT);
        }
    }
}

unsafe fn draw_idle(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, snap: &MonitorSnapshot, fonts: &Fonts, accent: u32) {
    let (time, _) = clock_texts();
    let (pct, ac) = BAT.get();
    let temp = snap.weather.as_ref().map(|c| format!("{:.0}°", c.temp_c.round()));
    if let Some(tp) = temp.as_deref() {
        SelectObject(dc, fonts.glyph);
        text(dc, "\u{E753}", RECT { left: sc(10), top: top_pad, right: sc(30), bottom: h }, SKY_BLUE, DT_CENTER);
        SelectObject(dc, fonts.semi);
        text(dc, tp, RECT { left: sc(30), top: top_pad, right: sc(68), bottom: h }, FG_WHITE, DT_LEFT);
    } else {
        draw_circle(dc, sc(16) as f32, mid as f32, sc(4) as f32, accent, 220);
        SelectObject(dc, fonts.small);
        text(dc, &snap.layout, RECT { left: sc(24), top: top_pad, right: sc(56), bottom: h }, FG_DIM, DT_LEFT);
    }
    SelectObject(dc, fonts.semi);
    text(dc, &time, RECT { left: sc(60), top: top_pad, right: w - sc(64), bottom: h }, FG_WHITE, DT_CENTER);
    if pct >= 0 {
        let bat_c = if ac { OK_GREEN } else if pct <= 20 { WAVE_CRIMSON } else { FG_DIM };
        battery(dc, RECT { left: w - sc(68), top: top_pad, right: w - sc(10), bottom: h }, pct, ac, bat_c, FG_DIM, fonts);
    } else {
        SelectObject(dc, fonts.small);
        text(dc, &format!("{}%", snap.cpu_pct), RECT { left: w - sc(56), top: top_pad, right: w - sc(12), bottom: h }, FG_DIM, DT_RIGHT);
    }
}

unsafe fn draw_music(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, m: &crate::quick::Media, lyric: Option<&str>, phase: f32, fonts: &Fonts, accent: u32) {
    let art_s = sc(24).max(16);
    let art = RECT { left: sc(8), top: mid - art_s / 2, right: sc(8) + art_s, bottom: mid + art_s / 2 };
    luna_view::draw_cover_or_badge(dc, art, &m.track_key, &m.cover_file, art_s as f32 * 0.55, OLED_BG, accent, fonts.glyph);
    super::viz::draw_equalizer(dc, w - sc(30), mid - sc(1), phase, accent);
    SelectObject(dc, fonts.semi);
    let line = lyric.filter(|s| !s.is_empty()).unwrap_or(if m.title.is_empty() { "Music" } else { &m.title });
    text(dc, line, RECT { left: art.right + sc(8), top: top_pad, right: w - sc(36), bottom: h - sc(2) }, FG_WHITE, DT_LEFT);
}

unsafe fn draw_download(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, dl: &super::monitors::DownloadInfo, fonts: &Fonts, accent: u32) {
    let col = if dl.steam { SKY_BLUE } else { accent };
    draw_arc_ring(dc, sc(20) as f32, mid as f32 - sc(1) as f32, sc(9) as f32, sc(2).max(2) as f32, dl.pct as f32 / 100.0, CARD_LINE, col);
    SelectObject(dc, fonts.semi);
    text(dc, &dl.name, RECT { left: sc(36), top: top_pad, right: w - sc(74), bottom: h - sc(4) }, FG_WHITE, DT_LEFT);
    SelectObject(dc, fonts.small);
    let right_lbl = if dl.mb_s >= 0.1 { format!("{}% {:.1}", dl.pct, dl.mb_s) } else { format!("{}%", dl.pct) };
    text(dc, &right_lbl, RECT { left: w - sc(74), top: top_pad, right: w - sc(12), bottom: h - sc(4) }, col, DT_RIGHT);
    let bar = RECT { left: sc(16), top: h - sc(4), right: w - sc(16), bottom: h - sc(2) };
    draw_progress(dc, bar, dl.pct as f32 / 100.0, CARD_LINE, col);
}

unsafe fn draw_timer(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, tm: &winrust_common::luna::island_state::TimerHudSnapshot, fonts: &Fonts) {
    let frac = if tm.total_secs > 0 { tm.remain_secs as f32 / tm.total_secs as f32 } else { 0.0 };
    draw_arc_ring(dc, sc(20) as f32, mid as f32, sc(9) as f32, sc(2).max(2) as f32, frac, CARD_LINE, WAVE_AMBER);
    SelectObject(dc, fonts.semi);
    let label = if tm.label.is_empty() { "Timer" } else { &tm.label };
    text(dc, label, RECT { left: sc(36), top: top_pad, right: w - sc(58), bottom: h }, FG_DIM, DT_LEFT);
    text(dc, &format!("{}:{:02}", tm.remain_secs / 60, tm.remain_secs % 60), RECT { left: w - sc(58), top: top_pad, right: w - sc(12), bottom: h }, WAVE_AMBER, DT_RIGHT);
}

unsafe fn draw_reminder(dc: HDC, w: i32, h: i32, top_pad: i32, mid: i32, rem: &winrust_common::luna::island_state::ReminderItem, fonts: &Fonts) {
    draw_circle(dc, sc(16) as f32, mid as f32, sc(4) as f32, WAVE_AMBER, 255);
    let btns = pill_buttons(PillKind::Reminder, w, h, top_pad);
    let snooze_r = btns[0].0;
    let done_r = btns[1].0;
    SelectObject(dc, fonts.semi);
    text(dc, &rem.text, RECT { left: sc(26), top: top_pad, right: snooze_r.left - sc(6), bottom: h - sc(2) }, FG_WHITE, DT_LEFT);
    round_fill(dc, snooze_r, CARD_ALT, sc(14) as f32);
    SelectObject(dc, fonts.small);
    let snz = t!("+10 мин", "+10m", ar: "+10 د", ja: "+10分", pt: "+10m", zh: "+10分", es: "+10m", de: "+10m", fr: "+10m", tr: "+10dk", tw: "+10分", uk: "+10 хв", pl: "+10m");
    text(dc, snz, snooze_r, WAVE_AMBER, DT_CENTER);
    round_fill(dc, done_r, mix(OLED_BG, OK_GREEN, 0.25), sc(14) as f32);
    text(dc, "✓", done_r, OK_GREEN, DT_CENTER);
}
