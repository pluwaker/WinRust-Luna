//! Profile manager (built-ins + custom CRUD, sanitized export, safe import) and dock controls (M5).

use super::*;
use std::path::Path;
use winrust_common::luna::{self as ln, media_prefs, profiles};

pub(super) const PRESET_LUNA05: &str = "luna05";
pub(super) const PRESET_AURORA: &str = "aurora";
pub(super) const PRESET_PULSE: &str = "pulse";

const DOCK_MAG_STEPS: [u8; 3] = [110, 125, 140];
const DOCK_GAP_STEPS: [u8; 3] = [8, 14, 20];

/// Display label for a built-in Luna preset id (or fallback id for custom profiles).
pub(crate) fn preset_label(id: &str) -> &'static str {
    match id.trim() {
        PRESET_AURORA => t!("Сияние", "Aurora", ar: "أورورا", ja: "オーロラ", pt: "Aurora", zh: "极光", es: "Aurora", de: "Aurora", fr: "Aurore", tr: "Aurora", tw: "極光", ko: "오로라", uk: "Сяйво", pl: "Zorza"),
        PRESET_PULSE => t!("Пульс", "Pulse", ar: "نبض", ja: "パルス", pt: "Pulso", zh: "脉动", es: "Pulso", de: "Puls", fr: "Pouls", tr: "Nabız", tw: "脈動", ko: "펄스", uk: "Пульс", pl: "Puls"),
        _ => t!("Луна 05", "Luna 05", ar: "لونا 05", ja: "Luna 05", pt: "Luna 05", zh: "Luna 05", es: "Luna 05", de: "Luna 05", fr: "Luna 05", tr: "Luna 05", tw: "Luna 05", ko: "Luna 05", uk: "Луна 05", pl: "Luna 05"),
    }
}

/// Display label for any built-in or user profile.
pub(crate) fn profile_label(id: &str, list: &[profiles::ProfileMeta]) -> String {
    let trimmed = id.trim();
    if profiles::is_builtin(trimmed) {
        return preset_label(trimmed).into();
    }
    list.iter()
        .find(|m| m.id == trimmed)
        .map(|m| m.name.trim())
        .filter(|n| !n.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

/// Cycles across built-in presets (`luna05`, `aurora`, `pulse`) and any user profiles in `list`.
pub(crate) fn next_profile_id(current: &str, list: &[profiles::ProfileMeta]) -> String {
    let mut ids: Vec<String> = profiles::BUILTIN_PROFILES.iter().map(|s| (*s).to_string()).collect();
    for m in list {
        if !ids.iter().any(|x| x == &m.id) {
            ids.push(m.id.clone());
        }
    }
    let cur = current.trim();
    match ids.iter().position(|x| x == cur) {
        Some(i) => ids[(i + 1) % ids.len()].clone(),
        None => ids[0].clone(),
    }
}

/// Generates a unique safe profile ID for duplicating `src_id`.
pub(crate) fn next_duplicate_id(src_id: &str, existing: &[profiles::ProfileMeta]) -> String {
    let raw: String = src_id.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(24).collect();
    let base = if raw.is_empty() { "profile" } else { raw.as_str() };
    let mut n = 1usize;
    loop {
        let cand = format!("{base}-copy-{n}");
        let taken = profiles::is_builtin(&cand) || existing.iter().any(|m| m.id == cand);
        if ln::is_safe_id(&cand) && !taken {
            return cand;
        }
        n += 1;
    }
}

/// Steps dock hover magnification percentage across `110% / 125% / 140%`.
pub(crate) fn next_dock_magnify_pct(cur: u8) -> u8 {
    DOCK_MAG_STEPS.iter().copied().find(|&s| s > cur).unwrap_or(DOCK_MAG_STEPS[0])
}

/// Steps dock bottom gap across `8 / 14 / 20 DIP`.
pub(crate) fn next_dock_gap_dip(cur: u8) -> u8 {
    DOCK_GAP_STEPS.iter().copied().find(|&s| s > cur).unwrap_or(DOCK_GAP_STEPS[0])
}

fn dock_magnify_on() -> Option<bool> { Some(media_prefs::load_media_prefs().dock_magnify) }
fn dock_magnify_pct_value() -> String { format!("{}%", media_prefs::load_media_prefs().dock_magnify_pct) }
fn dock_gap_value() -> String { format!("{} DIP", media_prefs::load_media_prefs().dock_gap_dip) }

fn active_profile_label() -> String {
    let id = ln::load().profile_id;
    let list = profiles::list_profiles();
    profile_label(&id, &list)
}

pub(super) fn profile_rows(profile: &ln::Profile) -> Vec<Row> {
    if !profile.enabled {
        return Vec::new();
    }
    let mut out = vec![
        Row::Cycle(
            t!("Дублировать профиль", "Duplicate profile", ar: "تكرار الملف الشخصي", ja: "プロファイルを複製", pt: "Duplicar perfil", zh: "复制配置文件", es: "Duplicar perfil", de: "Profil duplizieren", fr: "Dupliquer le profil", tr: "Profili çoğalt", tw: "複製設定檔", ko: "프로필 복제", uk: "Дублювати профіль", pl: "Duplikuj profil").into(),
            String::new,
            Op::LunaProfileDup,
        ),
        Row::Cycle(
            t!("Экспорт профиля (без личных данных)", "Export profile (sanitized)", ar: "تصدير الملف (دون بيانات شخصية)", ja: "プロファイルを書き出し（個人情報なし）", pt: "Exportar perfil (sem dados pessoais)", zh: "导出配置文件（不含个人数据）", es: "Exportar perfil (sin datos personales)", de: "Profil exportieren (bereinigt)", fr: "Exporter le profil (sans données perso)", tr: "Profili dışa aktar (kişisel verisiz)", tw: "匯出設定檔（不含個人資料）", ko: "프로필 내보내기(개인정보 제외)", uk: "Експорт профілю (без особистих даних)", pl: "Eksportuj profil (bez danych prywatnych)").into(),
            String::new,
            Op::LunaProfileExport,
        ),
        Row::Cycle(
            t!("Импорт профиля", "Import profile", ar: "استيراد ملف شخصي", ja: "プロファイルを読み込み", pt: "Importar perfil", zh: "导入配置文件", es: "Importar perfil", de: "Profil importieren", fr: "Importer un profil", tr: "Profil içe aktar", tw: "匯入設定檔", ko: "프로필 가져오기", uk: "Імпорт профілю", pl: "Importuj profil").into(),
            String::new,
            Op::LunaProfileImport,
        ),
    ];
    if !profiles::is_builtin(&profile.profile_id) {
        out.push(Row::Cycle(
            t!("Удалить профиль", "Delete profile", ar: "حذف الملف الشخصي", ja: "プロファイルを削除", pt: "Excluir perfil", zh: "删除配置文件", es: "Eliminar perfil", de: "Profil löschen", fr: "Supprimer le profil", tr: "Profili sil", tw: "刪除設定檔", ko: "프로필 삭제", uk: "Видалити профіль", pl: "Usuń profil").into(),
            active_profile_label,
            Op::LunaProfileDelete,
        ));
    }
    out
}

pub(super) fn dock_rows(profile: &ln::Profile) -> Vec<Row> {
    if !profile.enabled {
        return Vec::new();
    }
    vec![
        Row::Switch(
            t!("Увеличение иконок дока", "Dock icon magnification", ar: "تكبير أيقونات الشريط", ja: "ドックのアイコン拡大", pt: "Ampliação de ícones do dock", zh: "程序坞图标放大", es: "Ampliación de iconos del dock", de: "Dock-Symbolvergrößerung", fr: "Agrandissement des icônes du dock", tr: "Dock simge büyütme", tw: "Dock 圖示放大", ko: "도크 아이콘 확대", uk: "Збільшення іконок дока", pl: "Powiększanie ikon doku").into(),
            dock_magnify_on,
            Op::LunaDockMagnify,
        ),
        Row::Cycle(
            t!("Масштаб увеличения", "Magnification scale", ar: "نسبة التكبير", ja: "拡大倍率", pt: "Escala de ampliação", zh: "放大比例", es: "Escala de ampliación", de: "Vergrößerungsfaktor", fr: "Échelle d’agrandissement", tr: "Büyütme ölçeği", tw: "放大比例", ko: "확대 배율", uk: "Масштаб збільшення", pl: "Skala powiększenia").into(),
            dock_magnify_pct_value,
            Op::LunaDockMagnifyPct,
        ),
        Row::Cycle(
            t!("Отступ дока от низа", "Dock bottom gap", ar: "هامش الشريط السفلي", ja: "ドックの下余白", pt: "Margem inferior do dock", zh: "程序坞底部间距", es: "Margen inferior del dock", de: "Unterer Dock-Abstand", fr: "Marge inférieure du dock", tr: "Dock alt boşluğu", tw: "Dock 底部間距", ko: "도크 하단 여백", uk: "Відступ дока від низу", pl: "Odstęp doku od dołu").into(),
            dock_gap_value,
            Op::LunaDockGap,
        ),
    ]
}

fn profile_filter() -> String {
    format!("{}\0*.txt", t!("Профиль Luna", "Luna profile", ar: "ملف Luna", ja: "Luna プロファイル", pt: "Perfil Luna", zh: "Luna 配置文件", es: "Perfil Luna", de: "Luna-Profil", fr: "Profil Luna", tr: "Luna profili", tw: "Luna 設定檔", ko: "Luna 프로필", uk: "Профіль Luna", pl: "Profil Luna"))
}

fn save_file_dialog(owner: HWND, default_name: &str, filter: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW};
    let mut file = [0u16; 1024];
    let init: Vec<u16> = default_name.encode_utf16().collect();
    let n = init.len().min(file.len() - 1);
    file[..n].copy_from_slice(&init[..n]);
    let filter_w: Vec<u16> = format!("{filter}\0\0").encode_utf16().collect();
    let def_ext = wide("txt");
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter_w.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrDefExt = def_ext.as_ptr();
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
    (unsafe { GetSaveFileNameW(&mut ofn) } != 0).then(|| String::from_utf16_lossy(&file[..file.iter().position(|&c| c == 0).unwrap_or(0)]))
}

fn export_sanitized_to(dst: &Path, profile: &ln::Profile) -> std::io::Result<()> {
    let text = profiles::export_profile_sanitized(profile);
    winrust_common::style::write_atomic_bytes(dst, text.as_bytes())
}

fn import_profile_file_in(d: &Path, src: &Path) -> std::io::Result<ln::Profile> {
    let text = std::fs::read_to_string(src)?;
    profiles::import_profile_safe_in(d, &text, None)
}

fn update_dock_prefs_in(d: &Path, op: Op) -> std::io::Result<()> {
    let mut prefs = media_prefs::load_media_prefs_in(d);
    match op {
        Op::LunaDockMagnify => prefs.dock_magnify = !prefs.dock_magnify,
        Op::LunaDockMagnifyPct => prefs.dock_magnify_pct = next_dock_magnify_pct(prefs.dock_magnify_pct),
        Op::LunaDockGap => prefs.dock_gap_dip = next_dock_gap_dip(prefs.dock_gap_dip),
        _ => return Ok(()),
    }
    media_prefs::save_media_prefs_in(d, &prefs)
}

pub(crate) fn change_dock(op: Op) {
    if !ln::enabled() { return; }
    let res = ln::dir().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA")).and_then(|d| update_dock_prefs_in(&d, op));
    match res {
        Ok(()) => ln::broadcast(),
        Err(e) => note(tf!("Не удалось сохранить настройки дока: {}", "Could not save dock settings: {}", ar: "تعذّر حفظ إعدادات الشريط: {}", ja: "ドック設定を保存できませんでした: {}", pt: "Não foi possível salvar as configurações do dock: {}", zh: "无法保存程序坞设置：{}", es: "No se pudieron guardar los ajustes del dock: {}", de: "Dock-Einstellungen konnten nicht gespeichert werden: {}", fr: "Impossible d’enregistrer les réglages du dock : {}", tr: "Dock ayarları kaydedilemedi: {}", tw: "無法儲存 Dock 設定：{}", ko: "도크 설정을 저장할 수 없습니다: {}", uk: "Не вдалося зберегти параметри дока: {}", pl: "Nie udało się zapisać ustawień doku: {}", e)),
    }
}

pub(crate) fn duplicate_active() {
    if !ln::enabled() { return; }
    let cur = ln::load();
    let list = profiles::list_profiles();
    let new_id = next_duplicate_id(&cur.profile_id, &list);
    let new_name = format!("{} (copy)", profile_label(&cur.profile_id, &list));
    let res = profiles::duplicate_profile(&cur.profile_id, &new_id, &new_name).and_then(|_| ln::switch_profile(&new_id));
    match res {
        Ok(_) => {
            ln::broadcast();
            sync();
            note(tf!("Профиль скопирован: {}", "Profile duplicated: {}", ar: "تم نسخ الملف: {}", ja: "プロファイルを複製しました: {}", pt: "Perfil duplicado: {}", zh: "已复制配置文件：{}", es: "Perfil duplicado: {}", de: "Profil dupliziert: {}", fr: "Profil dupliqué : {}", tr: "Profil çoğaltıldı: {}", tw: "已複製設定檔：{}", ko: "프로필 복제됨: {}", uk: "Профіль скопійовано: {}", pl: "Zduplikowano profil: {}", new_name));
        }
        Err(e) => note(tf!("Не удалось дублировать профиль: {}", "Could not duplicate profile: {}", ar: "تعذّر تكرار الملف: {}", ja: "プロファイルを複製できませんでした: {}", pt: "Não foi possível duplicar o perfil: {}", zh: "无法复制配置文件：{}", es: "No se pudo duplicar el perfil: {}", de: "Profil konnte nicht dupliziert werden: {}", fr: "Impossible de dupliquer le profil : {}", tr: "Profil çoğaltılamadı: {}", tw: "無法複製設定檔：{}", ko: "프로필을 복제할 수 없습니다: {}", uk: "Не вдалося дублювати профіль: {}", pl: "Nie udało się zduplikować profilu: {}", e)),
    }
}

pub(crate) fn export_active(hwnd: HWND) {
    if !ln::enabled() { return; }
    let cur = ln::load();
    let suggested = format!("{}-sanitized.txt", cur.profile_id);
    let Some(path) = save_file_dialog(hwnd, &suggested, &profile_filter()) else { return; };
    match export_sanitized_to(Path::new(&path), &cur) {
        Ok(()) => note(tf!("Профиль экспортирован (без личных данных): {}", "Exported sanitized profile: {}", ar: "تم تصدير الملف دون بيانات شخصية: {}", ja: "個人情報なしで書き出しました: {}", pt: "Perfil exportado sem dados pessoais: {}", zh: "已导出不含个人数据的配置文件：{}", es: "Perfil exportado sin datos personales: {}", de: "Bereinigtes Profil exportiert: {}", fr: "Profil exporté sans données perso : {}", tr: "Kişisel verisiz dışa aktarıldı: {}", tw: "已匯出不含個人資料的設定檔：{}", ko: "개인정보 제외 내보내기 완료: {}", uk: "Профіль експортовано (без особистих даних): {}", pl: "Wyeksportowano profil bez danych prywatnych: {}", path)),
        Err(e) => note(tf!("Не удалось экспортировать профиль: {}", "Could not export profile: {}", ar: "تعذّر تصدير الملف: {}", ja: "プロファイルを書き出せませんでした: {}", pt: "Não foi possível exportar o perfil: {}", zh: "无法导出配置文件：{}", es: "No se pudo exportar el perfil: {}", de: "Profil konnte nicht exportiert werden: {}", fr: "Impossible d’exporter le profil : {}", tr: "Profil dışa aktarılamadı: {}", tw: "無法匯出設定檔：{}", ko: "프로필을 내보낼 수 없습니다: {}", uk: "Не вдалося експортувати профіль: {}", pl: "Nie udało się wyeksportować profilu: {}", e)),
    }
}

pub(crate) fn import_file(hwnd: HWND) {
    if !ln::enabled() { return; }
    let Some(path) = sys::pick_file(hwnd, &profile_filter()) else { return; };
    let res = ln::dir().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA")).and_then(|d| import_profile_file_in(&d, Path::new(&path))).and_then(|p| ln::switch_profile(&p.profile_id));
    match res {
        Ok(p) => {
            ln::broadcast();
            sync();
            note(tf!("Профиль импортирован: {}", "Profile imported: {}", ar: "تم استيراد الملف: {}", ja: "プロファイルを読み込みました: {}", pt: "Perfil importado: {}", zh: "已导入配置文件：{}", es: "Perfil importado: {}", de: "Profil importiert: {}", fr: "Profil importé : {}", tr: "Profil içe aktarıldı: {}", tw: "已匯入設定檔：{}", ko: "프로필 가져오기 완료: {}", uk: "Профіль імпортовано: {}", pl: "Zaimportowano profil: {}", p.profile_id));
        }
        Err(e) => note(tf!("Импорт отклонён (проверка безопасности B14): {}", "Import rejected (B14 safety check): {}", ar: "رُفض الاستيراد (فحص الأمان B14): {}", ja: "読み込みを拒否しました（B14 安全検査）: {}", pt: "Importação rejeitada (verificação B14): {}", zh: "导入已拒绝（B14 安全检查）：{}", es: "Importación rechazada (seguridad B14): {}", de: "Import abgelehnt (B14-Sicherheitsprüfung): {}", fr: "Import refusé (contrôle B14) : {}", tr: "İçe aktarma reddedildi (B14 güvenlik): {}", tw: "匯入已拒絕（B14 安全檢查）：{}", ko: "가져오기 거부됨(B14 안전 검사): {}", uk: "Імпорт відхилено (перевірка B14): {}", pl: "Import odrzucony (kontrola B14): {}", e)),
    }
}

pub(crate) fn delete_active() {
    if !ln::enabled() { return; }
    let cur = ln::load();
    if profiles::is_builtin(&cur.profile_id) { return; }
    match profiles::delete_profile(&cur.profile_id) {
        Ok(_) => {
            ln::broadcast();
            sync();
            note(t!("Профиль удалён, активна «Луна 05»", "Profile deleted; switched to Luna 05", ar: "تم حذف الملف والتبديل إلى Luna 05", ja: "プロファイルを削除し、Luna 05 に戻りました", pt: "Perfil excluído; voltou para Luna 05", zh: "已删除配置文件，已切换至 Luna 05", es: "Perfil eliminado; se cambió a Luna 05", de: "Profil gelöscht; zu Luna 05 gewechselt", fr: "Profil supprimé ; retour à Luna 05", tr: "Profil silindi; Luna 05 etkinleştirildi", tw: "已刪除設定檔，已切換至 Luna 05", ko: "프로필 삭제됨, Luna 05로 전환", uk: "Профіль видалено, активна «Луна 05»", pl: "Usunięto profil; przełączono na Luna 05").into());
        }
        Err(e) => note(tf!("Не удалось удалить профиль: {}", "Could not delete profile: {}", ar: "تعذّر حذف الملف: {}", ja: "プロファイルを削除できませんでした: {}", pt: "Não foi possível excluir o perfil: {}", zh: "无法删除配置文件：{}", es: "No se pudo eliminar el perfil: {}", de: "Profil konnte nicht gelöscht werden: {}", fr: "Impossible de supprimer le profil : {}", tr: "Profil silinemedi: {}", tw: "無法刪除設定檔：{}", ko: "프로필을 삭제할 수 없습니다: {}", uk: "Не вдалося видалити профіль: {}", pl: "Nie udało się usunąć profilu: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(id: &str, name: &str, builtin: bool) -> profiles::ProfileMeta {
        profiles::ProfileMeta { id: id.into(), name: name.into(), builtin, active: false, widget_count: 3 }
    }

    #[test]
    fn preset_cycling_includes_builtins_and_user_profiles() {
        let list = vec![meta("luna05", "Luna 05", true), meta("aurora", "Aurora", true), meta("pulse", "Пульс", true), meta("studio", "Studio", false)];
        assert_eq!(next_profile_id("luna05", &list), "aurora");
        assert_eq!(next_profile_id("aurora", &list), "pulse");
        assert_eq!(next_profile_id("pulse", &list), "studio");
        assert_eq!(next_profile_id("studio", &list), "luna05");
        assert_eq!(next_profile_id("unknown", &list), "luna05");
        assert_eq!(profile_label("studio", &list), "Studio");
        assert_ne!(preset_label("luna05"), preset_label("pulse"));
    }

    #[test]
    fn profile_rows_hide_delete_for_builtins_and_show_for_custom() {
        let has_op = |rows: &[Row], p: fn(&Op) -> bool| rows.iter().any(|r| matches!(r, Row::Cycle(_, _, op) | Row::Switch(_, _, op) if p(op)));
        for id in profiles::BUILTIN_PROFILES {
            let prof = ln::Profile { enabled: true, profile_id: (*id).into(), ..ln::Profile::default() };
            let r = profile_rows(&prof);
            assert!(has_op(&r, |o| matches!(o, Op::LunaProfileDup)));
            assert!(has_op(&r, |o| matches!(o, Op::LunaProfileExport)));
            assert!(has_op(&r, |o| matches!(o, Op::LunaProfileImport)));
            assert!(!has_op(&r, |o| matches!(o, Op::LunaProfileDelete)), "{id} must not show delete");
        }
        let custom = ln::Profile { enabled: true, profile_id: "my-studio".into(), ..ln::Profile::default() };
        assert!(has_op(&profile_rows(&custom), |o| matches!(o, Op::LunaProfileDelete)));
        assert!(profile_rows(&ln::Profile::default()).is_empty());
    }

    #[test]
    fn duplicate_id_is_unique_and_safe() {
        let existing = vec![meta("pulse-copy-1", "Pulse copy", false)];
        let id = next_duplicate_id("pulse", &existing);
        assert_eq!(id, "pulse-copy-2");
        assert!(ln::is_safe_id(&id));
    }

    #[test]
    fn dock_pref_cycling_and_persistence_preserve_other_fields() {
        assert_eq!(next_dock_magnify_pct(110), 125);
        assert_eq!(next_dock_magnify_pct(125), 140);
        assert_eq!(next_dock_magnify_pct(140), 110);
        assert_eq!(next_dock_magnify_pct(100), 110);
        assert_eq!(next_dock_gap_dip(8), 14);
        assert_eq!(next_dock_gap_dip(14), 20);
        assert_eq!(next_dock_gap_dip(20), 8);
        assert_eq!(next_dock_gap_dip(0), 8);

        let d = std::env::temp_dir().join(format!("winrust-settings-luna-dock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let init = media_prefs::MediaPrefs { pinned_app_id: "Spotify".into(), trace_enabled: true, top_gap_dip: 12, dock_magnify: true, dock_magnify_pct: 125, dock_gap_dip: 14, ..media_prefs::MediaPrefs::default() };
        media_prefs::save_media_prefs_in(&d, &init).unwrap();
        update_dock_prefs_in(&d, Op::LunaDockMagnify).unwrap();
        update_dock_prefs_in(&d, Op::LunaDockMagnifyPct).unwrap();
        update_dock_prefs_in(&d, Op::LunaDockGap).unwrap();
        let after = media_prefs::load_media_prefs_in(&d);
        assert_eq!(after.pinned_app_id, "Spotify");
        assert!(after.trace_enabled && after.top_gap_dip == 12);
        assert!(!after.dock_magnify);
        assert_eq!((after.dock_magnify_pct, after.dock_gap_dip), (140, 20));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sanitized_export_and_safe_import_roundtrip_and_reject_bad() {
        let d = std::env::temp_dir().join(format!("winrust-settings-luna-io-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut p = ln::Profile { enabled: true, profile_id: "luna05".into(), widgets: ln::presets::preset_widgets("luna05"), ..ln::Profile::default() };
        p.widgets[0].asset_id = "private.jpg".into();
        let exp = d.join("exp.txt");
        export_sanitized_to(&exp, &p).unwrap();
        let raw = std::fs::read_to_string(&exp).unwrap();
        assert!(!raw.contains("private.jpg"));
        let imported = import_profile_file_in(&d, &exp).unwrap();
        assert_ne!(imported.profile_id, "luna05");
        let bad = d.join("bad.txt");
        std::fs::write(&bad, "schema_version=99\nenabled=1\nprofile_id=x\n").unwrap();
        assert!(import_profile_file_in(&d, &bad).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
