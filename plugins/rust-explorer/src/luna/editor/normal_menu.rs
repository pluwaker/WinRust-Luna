//! Normal-mode widget context menu, direct photo picker, and native LRC/TXT lyrics importer.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{fs::File, io::Read, path::{Path, PathBuf}};
use winrust_common::{luna::{self, CMD_MEDIA_PIN_SOURCE, WidgetInstance, WidgetKind, lyrics::{self, LyricsSource}, media_prefs}, t, tf};
use windows::{
    Win32::{
        Foundation::HWND as WHWND,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
        UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
    },
    core::{HSTRING, PCWSTR},
};
use windows_sys::Win32::{Foundation::{HWND, POINT}, UI::WindowsAndMessaging::{CreatePopupMenu, SetForegroundWindow}};

use super::{city_dialog, crop_dialog, photo_picker, session};

const MAX_LYRICS_BYTES: usize = 2 * 1024 * 1024;
const PIN_AUTO_ID: usize = 100;
const PIN_SESSION_BASE: usize = 101;
const PIN_SESSION_CAP: usize = 16;

pub(super) fn supports_source_pin(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::NowPlaying | WidgetKind::RecordPlayer | WidgetKind::Lyrics | WidgetKind::Cover)
}

fn pin_session_label(display_name: &str, app_id: &str) -> String {
    let d = display_name.trim();
    if !d.is_empty() { d.to_string() } else { media_prefs::friendly_source_name(app_id) }
}

fn save_pinned_source(desktop_hwnd: HWND, app_id: &str) {
    let mut prefs = media_prefs::load_media_prefs();
    prefs.pinned_app_id = app_id.trim().to_string();
    match media_prefs::save_media_prefs(&prefs) {
        Ok(()) => { luna::broadcast_cmd(CMD_MEDIA_PIN_SOURCE); super::super::widgets::reload_media(); }
        Err(e) => crate::warn(desktop_hwnd, &e.to_string()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NormalCmd {
    PhotoAdd = 1, PhotoReplace = 2, PhotoCrop = 3, LyricsImport = 4, LyricsSource = 5,
    WeatherCity = 6, WeatherRefresh = 7, EditWidgets = 8, Hide = 9, TimerReset = 10,
}

impl NormalCmd {
    fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            1 => Self::PhotoAdd, 2 => Self::PhotoReplace, 3 => Self::PhotoCrop,
            4 => Self::LyricsImport, 5 => Self::LyricsSource, 6 => Self::WeatherCity,
            7 => Self::WeatherRefresh, 8 => Self::EditWidgets, 9 => Self::Hide,
            10 => Self::TimerReset,
            _ => return None,
        })
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::PhotoAdd | Self::PhotoReplace => "\u{E91B}",
            Self::PhotoCrop => "\u{E7A8}", Self::LyricsImport => "\u{E8A5}",
            Self::LyricsSource => "\u{E8AB}", Self::WeatherCity => "\u{E707}",
            Self::WeatherRefresh => "\u{E72C}", Self::EditWidgets => "\u{E70F}",
            Self::Hide => "\u{ED1A}", Self::TimerReset => "\u{E72C}",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::PhotoAdd => t!("Добавить фото…", "Add photo…", tw: "新增照片…"),
            Self::PhotoReplace => t!("Заменить фото…", "Replace photo…", tw: "更換照片…"),
            Self::PhotoCrop => t!("Кадрировать и масштабировать…", "Crop & zoom…", tw: "裁切與縮放…"),
            Self::LyricsImport => t!("Добавить LRC / TXT…", "Add LRC / TXT…", tw: "匯入 LRC / TXT…"),
            Self::LyricsSource => t!("Переключить источник текста", "Switch lyrics source", tw: "切換歌詞來源"),
            Self::WeatherCity => t!("Город погоды…", "Weather city…", tw: "天氣城市…"),
            Self::WeatherRefresh => t!("Обновить прогноз", "Refresh forecast", tw: "重新整理預報"),
            Self::TimerReset => t!("Сбросить таймер", "Reset timer", tw: "重設計時器"),
            Self::EditWidgets => t!("Изменить виджеты", "Edit widgets", tw: "編輯微件"),
            Self::Hide => t!("Скрыть", "Hide", tw: "隱藏"),
        }
    }
}

pub(super) fn menu_items_for(w: &WidgetInstance) -> Vec<NormalCmd> {
    let mut out = match w.kind {
        WidgetKind::Photo if w.asset_id.is_empty() => vec![NormalCmd::PhotoAdd],
        WidgetKind::Photo => vec![NormalCmd::PhotoCrop, NormalCmd::PhotoReplace],
        WidgetKind::Lyrics => vec![NormalCmd::LyricsImport, NormalCmd::LyricsSource],
        WidgetKind::Forecast => vec![NormalCmd::WeatherCity, NormalCmd::WeatherRefresh],
        WidgetKind::Timer => vec![NormalCmd::TimerReset],
        _ => Vec::new(),
    };
    out.extend([NormalCmd::EditWidgets, NormalCmd::Hide]);
    out
}

/// Picks and imports a photo, updating the active edit draft or committing directly in normal mode.
pub(crate) fn pick_photo_for_widget(owner: HWND, desktop_hwnd: HWND, widget_id: &str) {
    let Some(asset_id) = photo_picker::pick_and_import(owner) else { return; };
    if session::is_active() {
        let old_asset = session::find_widget(widget_id).map(|w| w.asset_id).unwrap_or_default();
        if let Some(Err(e)) = session::mutate_draft(|d| d.set_photo(widget_id, &asset_id, 50, 50, 100)) {
            session::set_error(Some(session::place_error_text(e).into()));
        }
        if !old_asset.is_empty() && old_asset != asset_id { super::super::widgets::refresh_photo_asset(&old_asset); }
        super::super::widgets::refresh_photo_asset(&asset_id);
        if !desktop_hwnd.is_null() { super::super::sync(desktop_hwnd); }
        return;
    }
    let mut profile = luna::load();
    let Some(w) = profile.widgets.iter_mut().find(|w| w.id == widget_id) else { return; };
    let old_asset = std::mem::replace(&mut w.asset_id, asset_id.clone());
    w.crop_x = 50; w.crop_y = 50; w.zoom = 100;
    match luna::commit_draft(&profile) {
        Ok(_) => {
            if !old_asset.is_empty() && old_asset != asset_id { super::super::widgets::refresh_photo_asset(&old_asset); }
            super::super::widgets::refresh_photo_asset(&asset_id);
            if !desktop_hwnd.is_null() { super::super::sync(desktop_hwnd); }
        }
        Err(e) => crate::warn(owner, &e.to_string()),
    }
}

fn read_lyrics_bounded(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| tf!("Не удалось открыть файл текста: {}", "Couldn't open lyrics file: {}", tw: "無法開啟歌詞檔案：{}", e))?;
    if f.metadata().is_ok_and(|m| m.len() > MAX_LYRICS_BYTES as u64) {
        return Err(t!("Файл текста слишком большой (максимум 2 МиБ).", "Lyrics file is too large (max 2 MiB).", tw: "歌詞檔案過大（上限 2 MiB）。").into());
    }
    let mut bytes = Vec::new();
    f.by_ref().take(MAX_LYRICS_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|e| tf!("Не удалось прочитать файл текста: {}", "Couldn't read lyrics file: {}", tw: "無法讀取歌詞檔案：{}", e))?;
    if bytes.is_empty() { return Err(t!("Выбран пустой файл текста.", "Selected lyrics file is empty.", tw: "所選歌詞檔案為空。").into()); }
    if bytes.len() > MAX_LYRICS_BYTES {
        return Err(t!("Файл текста слишком большой (максимум 2 МиБ).", "Lyrics file is too large (max 2 MiB).", tw: "歌詞檔案過大（上限 2 MiB）。").into());
    }
    String::from_utf8(bytes).map_err(|_| t!("Файл текста должен быть в кодировке UTF-8.", "Lyrics file must be UTF-8 encoded.", tw: "歌詞檔案必須為 UTF-8 編碼。").into())
}

unsafe fn open_lyrics_file(owner: HWND) -> Option<PathBuf> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let label = HSTRING::from(t!("Тексты песен (*.lrc;*.txt)", "Lyrics files (*.lrc;*.txt)", tw: "歌詞檔案 (*.lrc;*.txt)"));
    let spec = HSTRING::from("*.lrc;*.txt");
    let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }]);
    let title = HSTRING::from(t!("Выберите файл LRC или TXT", "Choose an LRC or TXT file", tw: "選擇 LRC 或 TXT 檔案"));
    let _ = dialog.SetTitle(&title);
    dialog.Show(Some(WHWND(owner))).ok()?;
    let item = dialog.GetResult().ok()?;
    let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = pw.to_string().ok();
    CoTaskMemFree(Some(pw.0.cast()));
    s.map(PathBuf::from)
}

/// Opens a native `*.lrc;*.txt` picker, validates bounded UTF-8 content, and binds it to `track_key`.
pub(crate) fn import_lyrics_dialog(owner: HWND, track_key: &str) -> bool {
    let key = track_key.trim();
    if key.is_empty() || !luna::is_safe_id(key) {
        crate::warn(owner, t!("Сначала включите трек, чтобы привязать текст LRC / TXT.", "Start playing a track first to bind LRC / TXT lyrics.", tw: "請先播放曲目以綁定 LRC / TXT 歌詞。"));
        return false;
    }
    let Some(path) = (unsafe { open_lyrics_file(owner) }) else { return false; };
    let text = match read_lyrics_bounded(&path) { Ok(s) => s, Err(msg) => { crate::warn(owner, &msg); return false; } };
    if lyrics::parse_lrc_or_txt(&text).is_none() {
        crate::warn(owner, t!("Файл не содержит строк LRC или обычного текста.", "File contains no valid LRC or plain text lines.", tw: "檔案不含有效的 LRC 或純文字歌詞。"));
        return false;
    }
    if let Err(e) = lyrics::save_bound_lyrics(key, &text) {
        crate::warn(owner, &tf!("Не удалось сохранить текст: {}", "Couldn't save lyrics: {}", tw: "無法儲存歌詞：{}", e));
        return false;
    }
    true
}

/// Shows the normal-mode native WinRust popup menu for a desktop widget at screen coordinates `pt`.
pub(crate) fn show_normal_context_menu(desktop_hwnd: HWND, widget_id: &str, pt: POINT) {
    let Some(w) = luna::load().widgets.into_iter().find(|x| x.id == widget_id) else { return; };
    let items = menu_items_for(&w);
    let pin_media = supports_source_pin(w.kind);
    let snap = if pin_media { luna::media::load_media_snapshot().unwrap_or_default() } else { Default::default() };
    let prefs = if pin_media { media_prefs::load_media_prefs() } else { Default::default() };
    let picked = unsafe {
        let m = CreatePopupMenu();
        if m.is_null() { return; }
        let mut sep_added = false;
        for &cmd in &items {
            if cmd == NormalCmd::EditWidgets && !sep_added && items.len() > 2 { crate::menu::sep(m); sep_added = true; }
            crate::menu::item(m, cmd as usize, cmd.glyph(), cmd.label(), false);
        }
        if pin_media {
            crate::menu::sep(m);
            let pin = prefs.pinned_app_id.trim();
            crate::menu::item(m, PIN_AUTO_ID, "\u{E8D6}", t!("Источник: Авто", "Source: Auto", tw: "來源：自動"), pin.is_empty());
            for (i, sess) in snap.sessions.iter().take(PIN_SESSION_CAP).enumerate() {
                let lbl = pin_session_label(&sess.display_name, &sess.app_id);
                crate::menu::item(m, PIN_SESSION_BASE + i, "\u{E8D6}", &lbl, !pin.is_empty() && pin.eq_ignore_ascii_case(sess.app_id.trim()));
            }
        }
        SetForegroundWindow(desktop_hwnd);
        crate::menu::track_at(desktop_hwnd, m, Some(pt))
    };
    if pin_media && picked == PIN_AUTO_ID as i32 { save_pinned_source(desktop_hwnd, ""); return; }
    if pin_media && picked >= PIN_SESSION_BASE as i32 {
        if let Some(sess) = snap.sessions.get((picked as usize).saturating_sub(PIN_SESSION_BASE)) {
            save_pinned_source(desktop_hwnd, &sess.app_id);
        }
        return;
    }
    let Some(cmd) = NormalCmd::from_id(picked) else { return; };
    match cmd {
        NormalCmd::PhotoAdd | NormalCmd::PhotoReplace => pick_photo_for_widget(desktop_hwnd, desktop_hwnd, widget_id),
        NormalCmd::PhotoCrop => crop_dialog::open(desktop_hwnd, widget_id),
        NormalCmd::LyricsImport => {
            let key = luna::media::load_media_snapshot().map(|s| s.track_key).unwrap_or_default();
            if import_lyrics_dialog(desktop_hwnd, &key) { super::super::widgets::reload_media(); }
        }
        NormalCmd::LyricsSource => {
            let next = match lyrics::load_lyrics_source() {
                LyricsSource::LocalOnly => LyricsSource::LocalThenLrclib,
                LyricsSource::LocalThenLrclib => LyricsSource::LocalOnly,
            };
            match lyrics::save_lyrics_source(next) {
                Ok(()) => super::super::widgets::reload_media(),
                Err(e) => crate::warn(desktop_hwnd, &e.to_string()),
            }
        }
        NormalCmd::WeatherCity => city_dialog::open(desktop_hwnd),
        NormalCmd::WeatherRefresh => super::super::widgets::reload_weather(),
        NormalCmd::TimerReset => super::super::widgets::reset_timer(&w.content_id, widget_id),
        NormalCmd::EditWidgets => session::enter_edit(desktop_hwnd),
        NormalCmd::Hide => {
            let mut p = luna::load();
            if let Some(target) = p.widgets.iter_mut().find(|x| x.id == widget_id) {
                target.visible = false;
                match luna::commit_draft(&p) {
                    Ok(_) => super::super::sync(desktop_hwnd),
                    Err(e) => crate::warn(desktop_hwnd, &e.to_string()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::luna::Anchor;

    #[test]
    fn normal_menu_items_match_widget_kind_and_photo_state() {
        let pe = WidgetInstance::new("p1", WidgetKind::Photo, Anchor::Left, 0, 0, 1, 1);
        assert_eq!(menu_items_for(&pe), vec![NormalCmd::PhotoAdd, NormalCmd::EditWidgets, NormalCmd::Hide]);
        let mut pf = pe.clone(); pf.asset_id = "img.png".into();
        assert_eq!(menu_items_for(&pf), vec![NormalCmd::PhotoCrop, NormalCmd::PhotoReplace, NormalCmd::EditWidgets, NormalCmd::Hide]);
        assert_eq!(menu_items_for(&WidgetInstance::new("l1", WidgetKind::Lyrics, Anchor::Left, 0, 0, 2, 1)), vec![NormalCmd::LyricsImport, NormalCmd::LyricsSource, NormalCmd::EditWidgets, NormalCmd::Hide]);
        assert_eq!(menu_items_for(&WidgetInstance::new("w1", WidgetKind::Forecast, Anchor::Right, 0, 0, 2, 1)), vec![NormalCmd::WeatherCity, NormalCmd::WeatherRefresh, NormalCmd::EditWidgets, NormalCmd::Hide]);
        assert_eq!(menu_items_for(&WidgetInstance::new("c1", WidgetKind::Clock, Anchor::Right, 0, 0, 1, 1)), vec![NormalCmd::EditWidgets, NormalCmd::Hide]);
        assert!(supports_source_pin(WidgetKind::NowPlaying) && supports_source_pin(WidgetKind::RecordPlayer) && supports_source_pin(WidgetKind::Lyrics));
        assert!(!supports_source_pin(WidgetKind::Photo) && !supports_source_pin(WidgetKind::Clock));
        assert_eq!(pin_session_label("", "chrome.exe"), "Chrome");
        assert_eq!(pin_session_label("Яндекс Музыка", "Yandex.Music"), "Яндекс Музыка");
    }
}
