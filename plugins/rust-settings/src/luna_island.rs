//! Dynamic Island Pro, smart guides, and widget animation toggles (M6).

use super::*;
use std::path::Path;
use winrust_common::luna::{self as ln, media_prefs};

fn smart_guides_on() -> Option<bool> { Some(media_prefs::load_media_prefs().smart_guides) }
fn widget_animations_on() -> Option<bool> { Some(media_prefs::load_media_prefs().widget_animations) }
fn island_dashboard_on() -> Option<bool> { Some(media_prefs::load_media_prefs().island_dashboard) }
fn island_wave_on() -> Option<bool> { Some(media_prefs::load_media_prefs().island_wave) }
fn island_idle_pill_on() -> Option<bool> { Some(media_prefs::load_media_prefs().island_idle_pill) }
fn island_monitors_on() -> Option<bool> { Some(media_prefs::load_media_prefs().island_monitors) }

fn wave_mode_label(m: media_prefs::WaveColorMode) -> &'static str {
    match m {
        media_prefs::WaveColorMode::Accent => t!("Акцентный", "Accent", ar: "لون التمييز", ja: "アクセント", pt: "Destaque", zh: "强调色", es: "Énfasis", de: "Akzent", fr: "Accent", tr: "Vurgu", tw: "強調色", ko: "강조색", uk: "Акцентний", pl: "Akcent"),
        media_prefs::WaveColorMode::Cover => t!("Цвет обложки", "Cover art", ar: "لون الغلاف", ja: "ジャケット色", pt: "Cor da capa", zh: "封面颜色", es: "Color de portada", de: "Cover-Farbe", fr: "Couleur pochette", tr: "Kapak rengi", tw: "封面色彩", ko: "커버 색상", uk: "Колір обкладинки", pl: "Kolor okładki"),
        media_prefs::WaveColorMode::Custom => t!("На выбор", "Custom", ar: "مخصّص", ja: "カスタム", pt: "Personalizado", zh: "自定义", es: "Personalizado", de: "Benutzerdefiniert", fr: "Personnalisé", tr: "Özel", tw: "自訂", ko: "사용자 지정", uk: "На вибір", pl: "Własny"),
    }
}

pub(crate) fn wave_mode_choices() -> (Vec<String>, Option<usize>) {
    let cur = media_prefs::load_media_prefs().island_wave_mode;
    let items = media_prefs::WaveColorMode::ALL.iter().map(|&m| wave_mode_label(m).to_string()).collect();
    let idx = media_prefs::WaveColorMode::ALL.iter().position(|&m| m == cur);
    (items, idx)
}

fn wave_mode_value() -> String { wave_mode_label(media_prefs::load_media_prefs().island_wave_mode).to_string() }
fn wave_color_value() -> String { format!("#{:06X}", media_prefs::load_media_prefs().island_wave_color & 0x00FF_FFFF) }

pub(super) fn rows(profile: &ln::Profile) -> Vec<Row> {
    if !profile.enabled {
        return Vec::new();
    }
    vec![
        Row::Switch(
            t!("Направляющие выравнивания", "Alignment smart guides", ar: "أدلة المحاذاة الذكية", ja: "配置スマートガイド", pt: "Guias inteligentes de alinhamento", zh: "对齐辅助线", es: "Guías inteligentes de alineación", de: "Ausrichtungshilfslinien", fr: "Guides d’alignement intelligents", tr: "Akıllı hizalama kılavuzları", tw: "對齊輔助線", ko: "정렬 스마트 가이드", uk: "Напрямні вирівнювання", pl: "Inteligentne prowadnice wyrównania").into(),
            smart_guides_on,
            Op::LunaSmartGuides,
        ),
        Row::Switch(
            t!("Плавные анимации виджетов", "Smooth widget animations", ar: "رسوم متحركة سلسة للأدوات", ja: "ウィジェットの滑らかなアニメーション", pt: "Animações suaves dos widgets", zh: "小组件流畅动画", es: "Animaciones fluidas de widgets", de: "Flüssige Widget-Animationen", fr: "Animations fluides des widgets", tr: "Akıcı araç animasyonları", tw: "小工具流暢動畫", ko: "부드러운 위젯 애니메이션", uk: "Плавні анімації віджетів", pl: "Płynne animacje widżetów").into(),
            widget_animations_on,
            Op::LunaWidgetAnimations,
        ),
        Row::Switch(
            t!("Панель Dynamic Island (7 вкладок)", "Dynamic Island dashboard (7 tabs)", ar: "لوحة Dynamic Island (7 تبويبات)", ja: "Dynamic Island パネル（7タブ）", pt: "Painel Dynamic Island (7 abas)", zh: "灵动岛面板（7 个标签页）", es: "Panel Dynamic Island (7 pestañas)", de: "Dynamic-Island-Panel (7 Tabs)", fr: "Panneau Dynamic Island (7 onglets)", tr: "Dynamic Island paneli (7 sekme)", tw: "動態島面板（7 個分頁）", ko: "Dynamic Island 패널(7개 탭)", uk: "Панель Dynamic Island (7 вкладок)", pl: "Panel Dynamic Island (7 kart)").into(),
            island_dashboard_on,
            Op::LunaIslandDashboard,
        ),
        Row::Switch(
            t!("Волна музыки на островке", "Music wave on Dynamic Island", ar: "موجة الموسيقى في الجزيرة", ja: "アイランドの音楽波形", pt: "Onda musical na ilha", zh: "灵动岛音乐波形", es: "Onda musical en la isla", de: "Musikwelle auf der Insel", fr: "Onde musicale sur l’îlot", tr: "Adada müzik dalgası", tw: "動態島音樂波形", ko: "아일랜드 음악 파형", uk: "Хвиля музики на острівці", pl: "Fala muzyki na wyspie").into(),
            island_wave_on,
            Op::LunaIslandWave,
        ),
        Row::Cycle(
            t!("Цвет волны островка", "Island wave color", ar: "لون موجة الجزيرة", ja: "アイランド波形の色", pt: "Cor da onda da ilha", zh: "灵动岛波形颜色", es: "Color de la onda", de: "Wellenfarbe der Insel", fr: "Couleur de l’onde", tr: "Ada dalga rengi", tw: "動態島波形色彩", ko: "아일랜드 파형 색상", uk: "Колір хвилі острівця", pl: "Kolor fali wyspy").into(),
            wave_mode_value,
            Op::LunaIslandWaveMode,
        ),
        Row::Cycle(
            t!("Свой цвет волны", "Custom wave color", ar: "لون موجة مخصّص", ja: "カスタム波形カラー", pt: "Cor personalizada da onda", zh: "自定义波形颜色", es: "Color propio de onda", de: "Eigene Wellenfarbe", fr: "Couleur d’onde perso", tr: "Özel dalga rengi", tw: "自訂波形色彩", ko: "사용자 지정 파형 색", uk: "Власний колір хвилі", pl: "Własny kolor fali").into(),
            wave_color_value,
            Op::LunaIslandWaveColor,
        ),
        Row::Switch(
            t!("Показывать островок в покое", "Show island pill when idle", ar: "إظهار الجزيرة عند الخمول", ja: "待機時にアイランドを表示", pt: "Mostrar ilha quando ocioso", zh: "空闲时显示灵动岛", es: "Mostrar la isla en reposo", de: "Insel im Leerlauf anzeigen", fr: "Afficher l’îlot au repos", tr: "Boştayken adayı göster", tw: "閒置時顯示動態島", ko: "대기 시 아일랜드 표시", uk: "Показувати острівець у спокої", pl: "Pokazuj wyspę w spoczynku").into(),
            island_idle_pill_on,
            Op::LunaIslandIdlePill,
        ),
        Row::Switch(
            t!("Мониторинг загрузок и буфера", "Download & clipboard monitors", ar: "مراقبة التنزيلات والحافظة", ja: "ダウンロードとクリップボード監視", pt: "Monitores de downloads e área de transferência", zh: "下载与剪贴板监控", es: "Monitores de descargas y portapapeles", de: "Download- und Zwischenablage-Monitor", fr: "Moniteurs de téléchargements et presse-papiers", tr: "İndirme ve pano izleme", tw: "下載與剪貼簿監控", ko: "다운로드 및 클립보드 모니터", uk: "Моніторинг завантажень і буфера", pl: "Monitor pobierania i schowka").into(),
            island_monitors_on,
            Op::LunaIslandMonitors,
        ),
    ]
}

fn toggle_in(d: &Path, op: Op) -> std::io::Result<Option<bool>> {
    let mut prefs = media_prefs::load_media_prefs_in(d);
    let next = match op {
        Op::LunaSmartGuides => { prefs.smart_guides = !prefs.smart_guides; prefs.smart_guides }
        Op::LunaWidgetAnimations => { prefs.widget_animations = !prefs.widget_animations; prefs.widget_animations }
        Op::LunaIslandDashboard => { prefs.island_dashboard = !prefs.island_dashboard; prefs.island_dashboard }
        Op::LunaIslandWave => { prefs.island_wave = !prefs.island_wave; prefs.island_wave }
        Op::LunaIslandIdlePill => { prefs.island_idle_pill = !prefs.island_idle_pill; prefs.island_idle_pill }
        Op::LunaIslandMonitors => { prefs.island_monitors = !prefs.island_monitors; prefs.island_monitors }
        _ => return Ok(None),
    };
    media_prefs::save_media_prefs_in(d, &prefs)?;
    Ok(Some(next))
}

fn set_wave_mode_in(d: &Path, mode: media_prefs::WaveColorMode) -> std::io::Result<()> {
    let mut prefs = media_prefs::load_media_prefs_in(d);
    prefs.island_wave_mode = mode;
    media_prefs::save_media_prefs_in(d, &prefs)
}

fn set_wave_color_in(d: &Path, rgb24: u32) -> std::io::Result<()> {
    let mut prefs = media_prefs::load_media_prefs_in(d);
    prefs.island_wave_color = rgb24 & 0x00FF_FFFF;
    prefs.island_wave_mode = media_prefs::WaveColorMode::Custom;
    media_prefs::save_media_prefs_in(d, &prefs)
}

fn save_err(e: std::io::Error) {
    note(tf!("Не удалось сохранить настройки Dynamic Island: {}", "Could not save Dynamic Island settings: {}", ar: "تعذّر حفظ إعدادات Dynamic Island: {}", ja: "Dynamic Island の設定を保存できませんでした: {}", pt: "Não foi possível salvar as configurações do Dynamic Island: {}", zh: "无法保存灵动岛设置：{}", es: "No se pudieron guardar los ajustes de Dynamic Island: {}", de: "Dynamic-Island-Einstellungen konnten nicht gespeichert werden: {}", fr: "Impossible d’enregistrer les réglages de Dynamic Island : {}", tr: "Dynamic Island ayarları kaydedilemedi: {}", tw: "無法儲存動態島設定：{}", ko: "Dynamic Island 설정을 저장할 수 없습니다: {}", uk: "Не вдалося зберегти налаштування Dynamic Island: {}", pl: "Nie udało się zapisać ustawień Dynamic Island: {}", e));
}

pub(crate) fn choose_wave_mode(hwnd: HWND, idx: usize) {
    if !ln::enabled() { return; }
    let Some(&mode) = media_prefs::WaveColorMode::ALL.get(idx) else { return };
    let res = ln::dir().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA")).and_then(|d| set_wave_mode_in(&d, mode));
    match res {
        Ok(()) => {
            ln::broadcast_cmd(ln::CMD_RELOAD);
            if mode == media_prefs::WaveColorMode::Custom { pick_wave_color(hwnd); }
        }
        Err(e) => save_err(e),
    }
}

pub(crate) fn pick_wave_color(hwnd: HWND) {
    if !ln::enabled() { return; }
    let cur = media_prefs::load_media_prefs().island_wave_color;
    let start_ref = winrust_common::luna::tokens::colorref(cur);
    let Some(picked_ref) = sys::pick_color(hwnd, start_ref) else { return };
    let rgb24 = ((picked_ref & 0xFF) << 16) | (picked_ref & 0xFF00) | ((picked_ref >> 16) & 0xFF);
    let res = ln::dir().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA")).and_then(|d| set_wave_color_in(&d, rgb24));
    match res {
        Ok(()) => ln::broadcast_cmd(ln::CMD_RELOAD),
        Err(e) => save_err(e),
    }
}

pub(crate) fn toggle(op: Op) {
    if !ln::enabled() {
        return;
    }
    let res = ln::dir()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA"))
        .and_then(|d| toggle_in(&d, op));
    match res {
        Ok(Some(_)) => ln::broadcast_cmd(ln::CMD_RELOAD),
        Ok(None) => {}
        Err(e) => save_err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPS: [Op; 6] = [
        Op::LunaSmartGuides,
        Op::LunaWidgetAnimations,
        Op::LunaIslandDashboard,
        Op::LunaIslandWave,
        Op::LunaIslandIdlePill,
        Op::LunaIslandMonitors,
    ];

    fn get_flag(p: &media_prefs::MediaPrefs, op: Op) -> bool {
        match op {
            Op::LunaSmartGuides => p.smart_guides,
            Op::LunaWidgetAnimations => p.widget_animations,
            Op::LunaIslandDashboard => p.island_dashboard,
            Op::LunaIslandWave => p.island_wave,
            Op::LunaIslandIdlePill => p.island_idle_pill,
            Op::LunaIslandMonitors => p.island_monitors,
            _ => unreachable!(),
        }
    }

    #[test]
    fn all_six_toggles_flip_persist_and_preserve_other_fields() {
        let d = std::env::temp_dir().join(format!("winrust-settings-luna-island-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let init = media_prefs::MediaPrefs {
            pinned_app_id: "Spotify".into(),
            trace_enabled: true,
            top_gap_dip: 12,
            dock_magnify: false,
            dock_magnify_pct: 140,
            dock_gap_dip: 20,
            ..media_prefs::MediaPrefs::default()
        };
        media_prefs::save_media_prefs_in(&d, &init).unwrap();

        for op in OPS {
            assert_eq!(toggle_in(&d, op).unwrap(), Some(false));
            let after_off = media_prefs::load_media_prefs_in(&d);
            assert!(!get_flag(&after_off, op));
            for other in OPS {
                if !std::mem::discriminant(&other).eq(&std::mem::discriminant(&op)) {
                    assert!(get_flag(&after_off, other), "other toggle must stay unchanged");
                }
            }
            assert_eq!(after_off.pinned_app_id, "Spotify");
            assert!(after_off.trace_enabled);
            assert_eq!((after_off.top_gap_dip, after_off.dock_magnify, after_off.dock_magnify_pct, after_off.dock_gap_dip), (12, false, 140, 20));

            assert_eq!(toggle_in(&d, op).unwrap(), Some(true));
            assert_eq!(media_prefs::load_media_prefs_in(&d), init);
        }

        assert_eq!(toggle_in(&d, Op::LunaToggle).unwrap(), None);
        assert_eq!(media_prefs::load_media_prefs_in(&d), init);

        set_wave_mode_in(&d, media_prefs::WaveColorMode::Cover).unwrap();
        let after_mode = media_prefs::load_media_prefs_in(&d);
        assert_eq!(after_mode.island_wave_mode, media_prefs::WaveColorMode::Cover);
        assert_eq!(after_mode.pinned_app_id, "Spotify");

        set_wave_color_in(&d, 0x33AAFF).unwrap();
        let after_col = media_prefs::load_media_prefs_in(&d);
        assert_eq!(after_col.island_wave_mode, media_prefs::WaveColorMode::Custom);
        assert_eq!(after_col.island_wave_color, 0x33AAFF);
        assert_eq!(after_col.dock_gap_dip, 20);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn island_rows_render_only_when_luna_enabled() {
        assert!(rows(&ln::Profile::default()).is_empty());
        let r = rows(&ln::Profile { enabled: true, ..ln::Profile::default() });
        assert_eq!(r.len(), 8);
        let switch_labels = [
            (0, "Направляющие выравнивания", "Alignment smart guides", Op::LunaSmartGuides),
            (1, "Плавные анимации виджетов", "Smooth widget animations", Op::LunaWidgetAnimations),
            (2, "Панель Dynamic Island (7 вкладок)", "Dynamic Island dashboard (7 tabs)", Op::LunaIslandDashboard),
            (3, "Волна музыки на островке", "Music wave on Dynamic Island", Op::LunaIslandWave),
            (6, "Показывать островок в покое", "Show island pill when idle", Op::LunaIslandIdlePill),
            (7, "Мониторинг загрузок и буфера", "Download & clipboard monitors", Op::LunaIslandMonitors),
        ];
        for (i, ru, en, expected_op) in switch_labels {
            match &r[i] {
                Row::Switch(label, _, op) => {
                    assert!(label == ru || label == en, "unexpected label at {i}: {label}");
                    assert_eq!(std::mem::discriminant(op), std::mem::discriminant(&expected_op));
                }
                _ => panic!("row {i} must be Row::Switch"),
            }
        }
        assert!(matches!(&r[4], Row::Cycle(_, _, Op::LunaIslandWaveMode)));
        assert!(matches!(&r[5], Row::Cycle(_, _, Op::LunaIslandWaveColor)));
    }
}
