//! Inline synced lyrics view and source switcher/badge helpers for Luna's expanded Dynamic Island (C01, C03, C05).

use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use winrust_common::luna::{
    self,
    lyrics::{self, LyricsData},
    media_prefs,
};

static LYRICS_OPEN: AtomicBool = AtomicBool::new(false);

const VISIBLE_LINES: usize = 5;

#[derive(Default)]
struct LyricsCache {
    track_key: String,
    data: Option<LyricsData>,
    #[cfg(test)]
    loads: usize,
}

impl LyricsCache {
    fn get_with(&mut self, track_key: &str, loader: impl FnOnce(&str) -> Option<String>) -> Option<&LyricsData> {
        if track_key.is_empty() {
            self.track_key.clear();
            self.data = None;
            return None;
        }
        if self.track_key != track_key {
            self.track_key = track_key.to_string();
            self.data = loader(track_key).and_then(|raw| lyrics::parse_lrc_or_txt(&raw));
            #[cfg(test)]
            {
                self.loads += 1;
            }
        }
        self.data.as_ref()
    }
}

thread_local! {
    static CACHE: RefCell<LyricsCache> = RefCell::new(LyricsCache::default());
}

/// Returns the currently active synced lyric line text (without word tags), if available.
pub(super) fn current_line_text(track_key: &str, pos_ms: i64) -> Option<String> {
    CACHE.with_borrow_mut(|c| {
        let data = c.get_with(track_key, lyrics::load_bound_lyrics)?;
        match data {
            LyricsData::Synced(lines) => {
                let idx = lyrics::active_line_index(lines, pos_ms)?;
                let clean = winrust_common::luna::lyrics_karaoke::strip_word_tags(&lines[idx].text);
                (!clean.trim().is_empty()).then_some(clean)
            }
            LyricsData::Plain(_) => None,
        }
    })
}

/// Whether the expanded Luna Dynamic Island is currently showing the inline lyrics pane.
pub(super) fn is_open() -> bool {
    LYRICS_OPEN.load(Relaxed)
}

/// Toggles the inline lyrics pane without closing the island.
pub(super) fn toggle() {
    LYRICS_OPEN.store(!LYRICS_OPEN.load(Relaxed), Relaxed);
}

/// Computes up to `VISIBLE_LINES` rows to display and whether each row is active.
/// C03: returns `active_idx == None` (no highlighted row!) before the first synced timestamp or for plain text.
pub(super) fn visible_lines(data: &LyricsData, pos_ms: i64) -> (Option<usize>, Vec<(String, bool)>) {
    match data {
        LyricsData::Synced(lines) => {
            if lines.is_empty() {
                return (None, Vec::new());
            }
            let active = lyrics::active_line_index(lines, pos_ms);
            let start = match active {
                Some(idx) => idx.saturating_sub(1).min(lines.len().saturating_sub(VISIBLE_LINES)),
                None => 0,
            };
            let end = (start + VISIBLE_LINES).min(lines.len());
            let rows = (start..end)
                .map(|i| {
                    let label = if lines[i].text.is_empty() { "···".to_string() } else { lines[i].text.clone() };
                    (label, active == Some(i))
                })
                .collect();
            (active, rows)
        }
        LyricsData::Plain(lines) => {
            let rows = lines.iter().take(VISIBLE_LINES).map(|s| (s.clone(), false)).collect();
            (None, rows)
        }
    }
}

/// Returns honest subtitle/badge text for the media source, flagging `pinned_missing` clearly (C01).
pub(super) fn subtitle_text(m: &crate::quick::Media, hot: Option<Btn>) -> String {
    if hot == Some(Btn::Output) {
        return OUTPUT_NAME.with_borrow(|n| {
            if n.is_empty() {
                t!("Устройство звука", "Sound output", ar: "إخراج الصوت", tw: "音效輸出", zh: "声音输出", es: "Salida de sonido", uk: "Пристрій виведення звуку", fr: "Sortie audio", de: "Audioausgabe", tr: "Ses çıkışı", pl: "Wyjście dźwięku").to_string()
            } else {
                n.clone()
            }
        });
    }
    if hot == Some(Btn::Lyrics) {
        return t!("Текст песни", "Lyrics", ar: "كلمات الأغنية", tw: "歌詞", zh: "歌词", es: "Letra", uk: "Текст пісні", fr: "Paroles", de: "Liedtext", tr: "Şarkı sözü", pl: "Tekst utworu").to_string();
    }
    if m.pinned_missing {
        return t!("Источник недоступен", "Source unavailable", ar: "المصدر غير متاح", tw: "來源無法使用", zh: "来源不可用", es: "Fuente no disponible", uk: "Джерело недоступне", fr: "Source indisponible", de: "Quelle nicht verfügbar", tr: "Kaynak kullanılamıyor", pl: "Źródło niedostępne").to_string();
    }
    let err = crate::luna::media_source::last_error(crate::quick::wall_ms());
    if !err.is_empty() {
        return err;
    }
    if hot == Some(Btn::Source) && m.sessions.len() > 1 {
        let name = media_prefs::friendly_source_name(&m.app_id);
        return if name.is_empty() { m.artist.clone() } else { format!("{name} ({}/{})", m.sessions.iter().position(|s| s.app_id.eq_ignore_ascii_case(&m.app_id)).map_or(1, |i| i + 1), m.sessions.len()) };
    }
    m.artist.clone()
}

/// Clicking the source area cycles/pins among live GSMTC sessions when multiple exist, or opens the player if single.
pub(super) unsafe fn on_source_click() {
    let m = media();
    if let Some(ref m) = m {
        if m.sessions.len() > 1 {
            let next = crate::luna::media_source::next_pin(&m.sessions, &m.pinned_app_id);
            crate::luna::media_source::set_pinned_app_id(&next);
            luna::broadcast_cmd(luna::CMD_MEDIA_PIN_SOURCE);
            crate::luna::media_pub::schedule_refresh(HWND_ISL.load(Relaxed));
            ST.with_borrow_mut(|s| s.dirty = true);
            return;
        }
    }
    ST.with_borrow_mut(State::fold);
    crate::quick::open_source();
}

/// Draws the inline synced lyrics pane inside the expanded Luna Dynamic Island (cached per `track_key`).
pub(super) unsafe fn draw_pane(
    dc: HDC,
    area: RECT,
    track_key: &str,
    pos_ms: i64,
    fonts: &Fonts,
    (bg, white, dim, accent): (u32, u32, u32, u32),
) {
    let div = RECT { left: area.left + sc(4), top: area.top, right: area.right - sc(4), bottom: area.top + sc(1).max(1) };
    round_fill(dc, div, mix(bg, white, 0.12), 1.0);
    let rows = CACHE.with_borrow_mut(|c| {
        let data = c.get_with(track_key, lyrics::load_bound_lyrics)?;
        Some(visible_lines(data, pos_ms))
    });
    let body = RECT { top: area.top + sc(8), bottom: area.bottom - sc(6), ..area };
    let Some((_, lines)) = rows.filter(|(_, v)| !v.is_empty()) else {
        SelectObject(dc, fonts.small);
        let empty = t!("Текст не найден", "Lyrics not found", ar: "لم يُعثر على كلمات", tw: "找不到歌詞", zh: "未找到歌词", es: "Letra no encontrada", uk: "Текст не знайдено", fr: "Paroles introuvables", de: "Kein Liedtext gefunden", tr: "Şarkı sözü bulunamadı", pl: "Nie znaleziono tekstu");
        text(dc, empty, body, dim, DT_CENTER);
        return;
    };
    let row_h = ((body.bottom - body.top) / VISIBLE_LINES as i32).max(sc(18));
    let total_h = row_h * lines.len() as i32;
    let mut y = body.top + ((body.bottom - body.top) - total_h).max(0) / 2;
    for (line, active) in &lines {
        let r = RECT { left: body.left, top: y, right: body.right, bottom: y + row_h };
        SelectObject(dc, if *active { fonts.semi } else { fonts.small });
        text(dc, line, r, if *active { mix(white, accent, 0.15) } else { dim }, DT_CENTER);
        y += row_h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c03_no_highlight_before_first_timestamp_and_exact_active_line() {
        let raw = "[00:05.00]First\n[00:10.00]Second\n[00:15.00]Third\n[00:20.00]Fourth\n";
        let data = lyrics::parse_lrc_or_txt(raw).unwrap();
        let (act0, rows0) = visible_lines(&data, 1_000);
        assert_eq!(act0, None);
        assert!(rows0.iter().all(|(_, active)| !active), "C03: no line highlighted before first stamp");

        let (act1, rows1) = visible_lines(&data, 12_000);
        assert_eq!(act1, Some(1));
        assert_eq!(rows1.iter().filter(|(_, a)| *a).count(), 1);
        assert!(rows1.iter().any(|(t, a)| t == "Second" && *a));
    }

    #[test]
    fn c05_lyrics_open_preserved_and_cache_reloads_only_on_track_key_change() {
        LYRICS_OPEN.store(true, Relaxed);
        let mut cache = LyricsCache::default();
        let lrc_a = "[00:01.00]Song A";
        let lrc_b = "[00:02.00]Song B";
        assert!(cache.get_with("k1", |_| Some(lrc_a.into())).is_some());
        assert!(cache.get_with("k1", |_| Some(lrc_a.into())).is_some());
        assert_eq!(cache.loads, 1, "same track_key must reuse cached parse");
        assert!(cache.get_with("k2", |_| Some(lrc_b.into())).is_some());
        assert_eq!(cache.loads, 2, "new track_key reloads once");
        assert!(is_open(), "C05: lyrics view stays open across track switches");
        LYRICS_OPEN.store(false, Relaxed);
    }

    #[test]
    fn plain_lyrics_have_no_active_highlight() {
        let data = lyrics::parse_lrc_or_txt("Line one\nLine two\n").unwrap();
        let (act, rows) = visible_lines(&data, 30_000);
        assert_eq!(act, None);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(_, a)| !a));
    }
}
