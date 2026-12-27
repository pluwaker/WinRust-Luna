//! Media source, lyrics source, and track-switch trace controls inside Luna Personalization (M4).

use super::*;
use winrust_common::luna::{lyrics, media, media_prefs, trace};

fn auto_label() -> &'static str {
    t!("Авто", "Auto", ar: "تلقائي", ja: "自動", pt: "Automático", zh: "自动", es: "Automático", de: "Automatisch", fr: "Auto", tr: "Otomatik", tw: "自動", ko: "자동", uk: "Авто", pl: "Auto")
}

/// Cycles `""` (Auto) -> each unique live session `app_id` -> `""`. Missing pins recover to Auto.
pub(crate) fn next_media_source(current: &str, sessions: &[media_prefs::MediaSessionInfo]) -> String {
    let mut ids: Vec<String> = Vec::with_capacity(sessions.len() + 1);
    ids.push(String::new());
    for s in sessions {
        let id = s.app_id.trim();
        if !id.is_empty() && !ids.iter().any(|x| x.eq_ignore_ascii_case(id)) {
            ids.push(id.to_string());
        }
    }
    let cur = current.trim();
    match ids.iter().position(|x| x.eq_ignore_ascii_case(cur)) {
        Some(i) => ids[(i + 1) % ids.len()].clone(),
        None => String::new(),
    }
}

/// Pure display label for the selected media source, appending `(unavailable)` when `pinned_missing` (`C01`).
pub(crate) fn media_source_label(pinned_app_id: &str, snap: Option<&media::MediaSnapshot>) -> String {
    let pin = pinned_app_id.trim();
    if pin.is_empty() {
        return auto_label().into();
    }
    let sessions = snap.map(|s| s.sessions.as_slice()).unwrap_or(&[]);
    let found = sessions.iter().find(|s| s.app_id.trim().eq_ignore_ascii_case(pin));
    let name = found
        .map(|s| {
            if s.display_name.trim().is_empty() {
                media_prefs::friendly_source_name(&s.app_id)
            } else {
                s.display_name.clone()
            }
        })
        .unwrap_or_else(|| media_prefs::friendly_source_name(pin));
    let missing = found.is_none()
        || snap.is_some_and(|s| s.pinned_missing && s.pinned_app_id.trim().eq_ignore_ascii_case(pin));
    if missing {
        tf!(
            "{} (недоступен)",
            "{} (unavailable)",
            ar: "{} (غير متاح)",
            ja: "{}（利用不可）",
            pt: "{} (indisponível)",
            zh: "{}（不可用）",
            es: "{} (no disponible)",
            de: "{} (nicht verfügbar)",
            fr: "{} (indisponible)",
            tr: "{} (kullanılamıyor)",
            tw: "{}（無法使用）",
            ko: "{} (사용 불가)",
            uk: "{} (недоступний)",
            pl: "{} (niedostępne)",
            name
        )
    } else {
        name
    }
}

fn media_source_value() -> String {
    let prefs = media_prefs::load_media_prefs();
    let snap = media::load_media_snapshot();
    media_source_label(&prefs.pinned_app_id, snap.as_ref())
}

/// Display label for the configured lyrics lookup source.
pub(crate) fn lyrics_source_label(src: lyrics::LyricsSource) -> &'static str {
    match src {
        lyrics::LyricsSource::LocalOnly => t!("Локальный LRC/TXT", "Local LRC/TXT", ar: "‏LRC/TXT محلي", ja: "ローカル LRC/TXT", pt: "LRC/TXT local", zh: "本地 LRC/TXT", es: "LRC/TXT local", de: "Lokale LRC/TXT", fr: "LRC/TXT local", tr: "Yerel LRC/TXT", tw: "本機 LRC/TXT", ko: "로컬 LRC/TXT", uk: "Локальний LRC/TXT", pl: "Lokalny LRC/TXT"),
        lyrics::LyricsSource::LocalThenLrclib => t!("Локальный + LRCLIB", "Local + LRCLIB", ar: "محلي + LRCLIB", ja: "ローカル + LRCLIB", pt: "Local + LRCLIB", zh: "本地 + LRCLIB", es: "Local + LRCLIB", de: "Lokal + LRCLIB", fr: "Local + LRCLIB", tr: "Yerel + LRCLIB", tw: "本機 + LRCLIB", ko: "로컬 + LRCLIB", uk: "Локальний + LRCLIB", pl: "Lokalny + LRCLIB"),
    }
}

/// Alternates between `LocalOnly` and `LocalThenLrclib`.
pub(crate) fn next_lyrics_source(src: lyrics::LyricsSource) -> lyrics::LyricsSource {
    match src {
        lyrics::LyricsSource::LocalOnly => lyrics::LyricsSource::LocalThenLrclib,
        lyrics::LyricsSource::LocalThenLrclib => lyrics::LyricsSource::LocalOnly,
    }
}

fn lyrics_source_value() -> String {
    lyrics_source_label(lyrics::load_lyrics_source()).into()
}

fn trace_on() -> Option<bool> {
    Some(media_prefs::load_media_prefs().trace_enabled)
}

fn trace_hint() -> String {
    let path = trace::trace_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| r"%APPDATA%\WinRust\luna\media\trace.csv".into());
    tf!(
        "Пишет анонимные тайминги в {} (без названий треков)",
        "Writes anonymized timings to {} (no track titles)",
        ar: "يكتب التوقيتات المجهولة في {} (دون عناوين المقاطع)",
        ja: "匿名タイミングを {} に記録（曲名なし）",
        pt: "Grava tempos anônimos em {} (sem títulos de faixa)",
        zh: "将匿名耗时写入 {}（不含曲目名称）",
        es: "Guarda tiempos anónimos en {} (sin títulos de pistas)",
        de: "Schreibt anonyme Zeiten nach {} (ohne Titelnamen)",
        fr: "Écrit des durées anonymes dans {} (sans titres)",
        tr: "Anonim süreleri {} dosyasına yazar (parça adı yok)",
        tw: "將匿名耗時寫入 {}（不含曲目標題）",
        ko: "익명 타이밍을 {}에 기록 (곡 제목 제외)",
        uk: "Пише анонімні таймінги в {} (без назв треків)",
        pl: "Zapisuje anonimowe czasy do {} (bez tytułów utworów)",
        path
    )
}

pub(super) fn rows(profile: &ln::Profile) -> Vec<Row> {
    if !profile.enabled {
        return Vec::new();
    }
    vec![
        Row::Cycle(
            t!("Источник музыки", "Media source", ar: "مصدر الموسيقى", ja: "音楽ソース", pt: "Fonte de mídia", zh: "媒体来源", es: "Fuente multimedia", de: "Medienquelle", fr: "Source multimédia", tr: "Medya kaynağı", tw: "媒體來源", ko: "미디어 소스", uk: "Джерело музики", pl: "Źródło muzyki").into(),
            media_source_value,
            Op::LunaMediaSource,
        ),
        Row::Cycle(
            t!("Источник текста песни", "Lyrics source", ar: "مصدر كلمات الأغنية", ja: "歌詞ソース", pt: "Fonte de letras", zh: "歌词来源", es: "Fuente de letras", de: "Liedtextquelle", fr: "Source des paroles", tr: "Şarkı sözü kaynağı", tw: "歌詞來源", ko: "가사 소스", uk: "Джерело тексту пісні", pl: "Źródło tekstu utworu").into(),
            lyrics_source_value,
            Op::LunaLyricsSource,
        ),
        Row::Hint(
            Box::new(Row::Switch(
                t!("Трассировка смены треков", "Track-switch trace", ar: "تتبّع تبديل المقاطع", ja: "曲切り替えトレース", pt: "Rastreamento de troca de faixa", zh: "切歌追踪", es: "Registro de cambio de pista", de: "Titelwechsel-Trace", fr: "Trace de changement de piste", tr: "Parça geçiş izleme", tw: "換曲追蹤", ko: "트랙 전환 추적", uk: "Трасування зміни треків", pl: "Śledzenie zmiany utworu").into(),
                trace_on,
                Op::LunaTrace,
            )),
            trace_hint(),
        ),
    ]
}

fn toggle_trace_in(d: &std::path::Path) -> std::io::Result<bool> {
    let mut prefs = media_prefs::load_media_prefs_in(d);
    prefs.trace_enabled = !prefs.trace_enabled;
    media_prefs::save_media_prefs_in(d, &prefs)?;
    Ok(prefs.trace_enabled)
}

pub(crate) fn cycle_media_source() {
    if !ln::enabled() {
        return;
    }
    let mut prefs = media_prefs::load_media_prefs();
    let sessions = media::load_media_snapshot().map(|s| s.sessions).unwrap_or_default();
    prefs.pinned_app_id = next_media_source(&prefs.pinned_app_id, &sessions);
    match media_prefs::save_media_prefs(&prefs) {
        Ok(()) => ln::broadcast_cmd(ln::CMD_MEDIA_PIN_SOURCE),
        Err(e) => note(tf!("Не удалось сохранить источник музыки: {}", "Could not save media source: {}", ar: "تعذّر حفظ مصدر الموسيقى: {}", ja: "音楽ソースを保存できませんでした: {}", pt: "Não foi possível salvar a fonte de mídia: {}", zh: "无法保存媒体来源：{}", es: "No se pudo guardar la fuente multimedia: {}", de: "Medienquelle konnte nicht gespeichert werden: {}", fr: "Impossible d’enregistrer la source multimédia : {}", tr: "Medya kaynağı kaydedilemedi: {}", tw: "無法儲存媒體來源：{}", ko: "미디어 소스를 저장할 수 없습니다: {}", uk: "Не вдалося зберегти джерело музики: {}", pl: "Nie udało się zapisać źródła muzyki: {}", e)),
    }
}

pub(crate) fn cycle_lyrics_source() {
    if !ln::enabled() {
        return;
    }
    let next = next_lyrics_source(lyrics::load_lyrics_source());
    match lyrics::save_lyrics_source(next) {
        Ok(()) => ln::broadcast_cmd(ln::CMD_MEDIA_CHANGED),
        Err(e) => note(tf!("Не удалось сохранить источник текста: {}", "Could not save lyrics source: {}", ar: "تعذّر حفظ مصدر كلمات الأغنية: {}", ja: "歌詞ソースを保存できませんでした: {}", pt: "Não foi possível salvar a fonte de letras: {}", zh: "无法保存歌词来源：{}", es: "No se pudo guardar la fuente de letras: {}", de: "Liedtextquelle konnte nicht gespeichert werden: {}", fr: "Impossible d’enregistrer la source des paroles : {}", tr: "Şarkı sözü kaynağı kaydedilemedi: {}", tw: "無法儲存歌詞來源：{}", ko: "가사 소스를 저장할 수 없습니다: {}", uk: "Не вдалося зберегти джерело тексту: {}", pl: "Nie udało się zapisać źródła tekstu: {}", e)),
    }
}

pub(crate) fn toggle_trace() {
    if !ln::enabled() {
        return;
    }
    let res = ln::dir()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA"))
        .and_then(|d| toggle_trace_in(&d));
    match res {
        Ok(_) => ln::broadcast_cmd(ln::CMD_MEDIA_PIN_SOURCE),
        Err(e) => note(tf!("Не удалось переключить трассировку треков: {}", "Could not toggle track trace: {}", ar: "تعذّر تبديل تتبّع المقاطع: {}", ja: "トラック追跡を切り替えられませんでした: {}", pt: "Não foi possível alternar o rastreamento de faixas: {}", zh: "无法切换切歌追踪：{}", es: "No se pudo cambiar el registro de pistas: {}", de: "Titelverfolgung konnte nicht umgeschaltet werden: {}", fr: "Impossible de basculer le suivi des pistes : {}", tr: "Parça izleme değiştirilemedi: {}", tw: "無法切換換曲追蹤：{}", ko: "트랙 추적을 전환할 수 없습니다: {}", uk: "Не вдалося перемкнути трасування треків: {}", pl: "Nie udało się przełączyć śledzenia utworów: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sess(app_id: &str, display_name: &str) -> media_prefs::MediaSessionInfo {
        media_prefs::MediaSessionInfo { app_id: app_id.into(), display_name: display_name.into(), playing: false, title: String::new() }
    }

    #[test]
    fn source_cycling_visits_auto_and_unique_live_sessions() {
        let live = [sess("Yandex.Music", "Яндекс Музыка"), sess("chrome.exe", "Chrome"), sess("CHROME.EXE", "Chrome")];
        assert_eq!(next_media_source("", &live), "Yandex.Music");
        assert_eq!(next_media_source("yandex.music", &live), "chrome.exe");
        assert_eq!(next_media_source("chrome.exe", &live), "");
        assert_eq!(next_media_source("gone.exe", &live), "");
        assert_eq!(next_media_source("", &[]), "");
        assert_eq!(next_media_source("gone.exe", &[]), "");
    }

    #[test]
    fn media_source_label_reports_auto_live_and_pinned_missing() {
        let snap = media::MediaSnapshot {
            pinned_app_id: "Yandex.Music".into(),
            pinned_missing: false,
            sessions: vec![sess("Yandex.Music", "Яндекс Музыка"), sess("chrome.exe", "")],
            ..media::MediaSnapshot::default()
        };
        assert_eq!(media_source_label("", Some(&snap)), auto_label());
        assert_eq!(media_source_label("yandex.music", Some(&snap)), "Яндекс Музыка");
        assert_eq!(media_source_label("chrome.exe", Some(&snap)), "Chrome");

        let missing = media_source_label("vlc.exe", Some(&snap));
        assert!(missing.contains("VLC") && missing != "VLC", "got: {missing}");

        let flagged = media::MediaSnapshot { pinned_missing: true, ..snap.clone() };
        let flagged_label = media_source_label("Yandex.Music", Some(&flagged));
        assert!(flagged_label.contains("Яндекс Музыка") && flagged_label != "Яндекс Музыка", "got: {flagged_label}");
        assert!(media_source_label("SpotifyAB.SpotifyMusic!Spotify", None).contains("Spotify"));
    }

    #[test]
    fn lyrics_source_label_and_toggle_alternate() {
        let local = lyrics_source_label(lyrics::LyricsSource::LocalOnly);
        let both = lyrics_source_label(lyrics::LyricsSource::LocalThenLrclib);
        assert_ne!(local, both);
        assert!(local.contains("LRC") && both.contains("LRCLIB"));
        assert_eq!(next_lyrics_source(lyrics::LyricsSource::LocalOnly), lyrics::LyricsSource::LocalThenLrclib);
        assert_eq!(next_lyrics_source(lyrics::LyricsSource::LocalThenLrclib), lyrics::LyricsSource::LocalOnly);
    }

    #[test]
    fn trace_toggle_flips_and_preserves_pinned_source() {
        let d = std::env::temp_dir().join(format!("winrust-settings-luna-trace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let initial = media_prefs::MediaPrefs { pinned_app_id: "Yandex.Music".into(), trace_enabled: false };
        media_prefs::save_media_prefs_in(&d, &initial).unwrap();
        assert!(toggle_trace_in(&d).unwrap());
        assert_eq!(media_prefs::load_media_prefs_in(&d), media_prefs::MediaPrefs { pinned_app_id: "Yandex.Music".into(), trace_enabled: true });
        assert!(!toggle_trace_in(&d).unwrap());
        assert!(!media_prefs::load_media_prefs_in(&d).trace_enabled);
        assert_eq!(media_prefs::load_media_prefs_in(&d).pinned_app_id, "Yandex.Music");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rows_only_render_when_luna_enabled() {
        assert!(rows(&ln::Profile::default()).is_empty());
        let on = ln::Profile { enabled: true, ..ln::Profile::default() };
        let r = rows(&on);
        assert_eq!(r.len(), 3);
        assert!(matches!(&r[0], Row::Cycle(_, _, Op::LunaMediaSource)));
        assert!(matches!(&r[1], Row::Cycle(_, _, Op::LunaLyricsSource)));
        assert!(matches!(&r[2], Row::Hint(inner, h) if matches!(inner.as_ref(), Row::Switch(_, _, Op::LunaTrace)) && h.contains("trace.csv")));
    }
}
