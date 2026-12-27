//! «Музыка и сцены» audio-reactive background scene controls persisted to `scene.txt` (C10, M5).

use super::*;
use std::path::Path;
use winrust_common::luna::{self as ln, scenes::{self, SceneColorMode, SceneConfig, SceneId, SceneTarget}};

const FPS_STEPS: [u8; 3] = [15, 30, 60];
const SENS_STEPS: [u16; 4] = [50, 100, 150, 200];
const BRIGHT_STEPS: [u8; 3] = [50, 80, 100];

/// Extended scene configuration combining `common::luna::scenes::SceneConfig` with settings-level audio/FPS/sensitivity keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtendedScene {
    pub(crate) base: SceneConfig,
    pub(crate) audio_reactive: bool,
    pub(crate) fps_limit: u8,
    pub(crate) sensitivity_pct: u16,
}

impl Default for ExtendedScene {
    fn default() -> Self {
        Self { base: SceneConfig::default(), audio_reactive: true, fps_limit: 30, sensitivity_pct: 100 }
    }
}

pub(super) fn heading() -> &'static str {
    t!("Музыка и сцены", "Music & scenes", ar: "الموسيقى والمشاهد", ja: "音楽とシーン", pt: "Música e cenas", zh: "音乐与场景", es: "Música y escenas", de: "Musik und Szenen", fr: "Musique et scènes", tr: "Müzik ve sahneler", tw: "音樂與場景", ko: "음악 및 장면", uk: "Музика та сцени", pl: "Muzyka i sceny")
}

pub(crate) fn scene_label(id: SceneId) -> &'static str {
    match id {
        SceneId::Loop => t!("01 · Петля", "01 · Loop", ar: "01 · حلقة", ja: "01 · ループ", pt: "01 · Loop", zh: "01 · 循环", es: "01 · Bucle", de: "01 · Schleife", fr: "01 · Boucle", tr: "01 · Döngü", tw: "01 · 迴圈", ko: "01 · 루프", uk: "01 · Петля", pl: "01 · Pętla"),
        SceneId::Bars => t!("02 · Столбцы", "02 · Bars", ar: "02 · أعمدة", ja: "02 · バー", pt: "02 · Barras", zh: "02 · 频谱柱", es: "02 · Barras", de: "02 · Balken", fr: "02 · Barres", tr: "02 · Çubuklar", tw: "02 · 長條", ko: "02 · 막대", uk: "02 · Стовпці", pl: "02 · Słupki"),
        SceneId::Halo => t!("03 · Ореол", "03 · Halo", ar: "03 · هالة", ja: "03 · ハロー", pt: "03 · Halo", zh: "03 · 光晕", es: "03 · Halo", de: "03 · Halo", fr: "03 · Halo", tr: "03 · Hale", tw: "03 · 光環", ko: "03 · 헤일로", uk: "03 · Ореол", pl: "03 · Aureola"),
        SceneId::Aurora => t!("04 · Сияние", "04 · Aurora", ar: "04 · شفق", ja: "04 · オーロラ", pt: "04 · Aurora", zh: "04 · 极光", es: "04 · Aurora", de: "04 · Aurora", fr: "04 · Aurore", tr: "04 · Aurora", tw: "04 · 極光", ko: "04 · 오로라", uk: "04 · Сяйво", pl: "04 · Zorza"),
        SceneId::Terrain => t!("05 · Рельеф", "05 · Terrain", ar: "05 · تضاريس", ja: "05 · 地形", pt: "05 · Relevo", zh: "05 · 地形", es: "05 · Relieve", de: "05 · Gelände", fr: "05 · Relief", tr: "05 · Arazi", tw: "05 · 地形", ko: "05 · 지형", uk: "05 · Рельєф", pl: "05 · Teren"),
        SceneId::WaveLine => t!("06 · Волна", "06 · Wave", ar: "06 · موجة", ja: "06 · 波形", pt: "06 · Onda", zh: "06 · 波线", es: "06 · Onda", de: "06 · Welle", fr: "06 · Onde", tr: "06 · Dalga", tw: "06 · 波紋", ko: "06 · 파형", uk: "06 · Хвиля", pl: "06 · Fala"),
        SceneId::Vinyl => t!("07 · Винил", "07 · Vinyl", ar: "07 · فينيل", ja: "07 · レコード", pt: "07 · Vinil", zh: "07 · 黑胶", es: "07 · Vinilo", de: "07 · Vinyl", fr: "07 · Vinyle", tr: "07 · Plak", tw: "07 · 黑膠", ko: "07 · 바이닐", uk: "07 · Вініл", pl: "07 · Winyl"),
        SceneId::Constellation => t!("08 · Созвездие", "08 · Constellation", ar: "08 · كوكبة", ja: "08 · 星座", pt: "08 · Constelação", zh: "08 · 星座", es: "08 · Constelación", de: "08 · Sternbild", fr: "08 · Constellation", tr: "08 · Takımyıldız", tw: "08 · 星座", ko: "08 · 별자리", uk: "08 · Сузір’я", pl: "08 · Konstelacja"),
        SceneId::Contours => t!("09 · Контуры", "09 · Contours", ar: "09 · حدود", ja: "09 · 等高線", pt: "09 · Contornos", zh: "09 · 等高线", es: "09 · Contornos", de: "09 · Konturen", fr: "09 · Contours", tr: "09 · Konturlar", tw: "09 · 等高線", ko: "09 · 등고선", uk: "09 · Контури", pl: "09 · Kontury"),
        SceneId::Matrix => t!("10 · Матрица", "10 · Matrix", ar: "10 · مصفوفة", ja: "10 · マトリックス", pt: "10 · Matriz", zh: "10 · 矩阵", es: "10 · Matriz", de: "10 · Matrix", fr: "10 · Matrice", tr: "10 · Matris", tw: "10 · 矩陣", ko: "10 · 매트릭스", uk: "10 · Матриця", pl: "10 · Macierz"),
        SceneId::LyricLine => t!("11 · Строка", "11 · Lyric line", ar: "11 · سطر", ja: "11 · 歌詞行", pt: "11 · Letra", zh: "11 · 歌词行", es: "11 · Letra", de: "11 · Liedzeile", fr: "11 · Paroles", tr: "11 · Söz satırı", tw: "11 · 歌詞行", ko: "11 · 가사 줄", uk: "11 · Рядок", pl: "11 · Wers"),
    }
}

pub(crate) fn color_mode_label(mode: SceneColorMode) -> &'static str {
    match mode {
        SceneColorMode::Accent => t!("Акцент", "Accent", ar: "لون التمييز", ja: "アクセント", pt: "Destaque", zh: "强调色", es: "Acento", de: "Akzent", fr: "Accent", tr: "Vurgu", tw: "強調色", ko: "강조색", uk: "Акцент", pl: "Akcent"),
        SceneColorMode::Album => t!("Альбом", "Album", ar: "الألبوم", ja: "アルバム", pt: "Álbum", zh: "专辑", es: "Álbum", de: "Album", fr: "Album", tr: "Albüm", tw: "專輯", ko: "앨범", uk: "Альбом", pl: "Album"),
        SceneColorMode::Dual => t!("Два цвета", "Dual color", ar: "لونان", ja: "2色", pt: "Duas cores", zh: "双色", es: "Dos colores", de: "Zweifarbig", fr: "Bicolore", tr: "Çift renk", tw: "雙色", ko: "두 가지 색", uk: "Два кольори", pl: "Dwa kolory"),
    }
}

pub(crate) fn next_scene_id(cur: SceneId) -> SceneId {
    let idx = SceneId::ALL.iter().position(|&s| s == cur).unwrap_or(0);
    SceneId::ALL[(idx + 1) % SceneId::ALL.len()]
}

pub(crate) fn next_color_mode(cur: SceneColorMode) -> SceneColorMode {
    match cur {
        SceneColorMode::Accent => SceneColorMode::Album,
        SceneColorMode::Album => SceneColorMode::Dual,
        SceneColorMode::Dual => SceneColorMode::Accent,
    }
}

pub(crate) fn next_fps(cur: u8) -> u8 { FPS_STEPS.iter().copied().find(|&s| s > cur).unwrap_or(FPS_STEPS[0]) }
pub(crate) fn next_sensitivity(cur: u16) -> u16 { SENS_STEPS.iter().copied().find(|&s| s > cur).unwrap_or(SENS_STEPS[0]) }
pub(crate) fn next_brightness(cur: u8) -> u8 { BRIGHT_STEPS.iter().copied().find(|&s| s > cur).unwrap_or(BRIGHT_STEPS[0]) }

fn norm_fps(v: u8) -> u8 { if FPS_STEPS.contains(&v) { v } else { 30 } }
fn norm_sens(v: u16) -> u16 { if SENS_STEPS.contains(&v) { v } else { 100 } }

pub(crate) fn format_extended_scene(cfg: &ExtendedScene) -> String {
    format!(
        "{}audio_reactive={}\nfps_limit={}\nsensitivity_pct={}\n",
        scenes::format_scene(&cfg.base),
        u8::from(cfg.audio_reactive),
        norm_fps(cfg.fps_limit),
        norm_sens(cfg.sensitivity_pct),
    )
}

pub(crate) fn parse_extended_scene(text: &str) -> ExtendedScene {
    let mut cfg = ExtendedScene { base: scenes::parse_scene(text), ..ExtendedScene::default() };
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        match k.trim() {
            "audio_reactive" => cfg.audio_reactive = v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"),
            "fps_limit" => if let Ok(n) = v.trim().parse::<u8>() { cfg.fps_limit = norm_fps(n); },
            "sensitivity_pct" => if let Ok(n) = v.trim().parse::<u16>() { cfg.sensitivity_pct = norm_sens(n); },
            _ => {}
        }
    }
    cfg
}

pub(crate) fn load_extended_in(d: &Path) -> ExtendedScene {
    std::fs::read_to_string(d.join(scenes::SCENE_FILE)).map(|t| parse_extended_scene(&t)).unwrap_or_default()
}

pub(crate) fn save_extended_in(d: &Path, cfg: &ExtendedScene) -> std::io::Result<()> {
    winrust_common::style::write_atomic_bytes(&d.join(scenes::SCENE_FILE), format_extended_scene(cfg).as_bytes())
}

pub(crate) fn reset_extended_in(d: &Path) -> std::io::Result<ExtendedScene> {
    let base = scenes::reset_scene_in(d)?;
    let def = ExtendedScene { base, ..ExtendedScene::default() };
    save_extended_in(d, &def)?;
    Ok(def)
}

fn load_current() -> ExtendedScene { ln::dir().map(|d| load_extended_in(&d)).unwrap_or_default() }
fn scene_on() -> Option<bool> { Some(load_current().base.target != SceneTarget::Off) }
fn scene_id_value() -> String { scene_label(load_current().base.scene_id).into() }
fn scene_audio_on() -> Option<bool> { Some(load_current().audio_reactive) }
fn scene_fps_value() -> String { format!("{} FPS", load_current().fps_limit) }
fn scene_color_value() -> String { color_mode_label(load_current().base.color_mode).into() }
fn scene_sens_value() -> String { format!("{}%", load_current().sensitivity_pct) }
fn scene_bright_value() -> String { format!("{}%", load_current().base.intensity_pct) }

fn audio_hint() -> &'static str {
    t!("Использует системный микс вывода (WASAPI loopback) без микрофона; замирает в тишине.", "Uses system audio output mix (WASAPI loopback), never the microphone; pauses in silence.", ar: "يستخدم مزيج صوت النظام (WASAPI loopback) دون الميكروفون؛ يتوقف عند الصمت.", ja: "マイクではなくシステムの再生ミックス（WASAPI ループバック）を使用します。無音時は停止します。", pt: "Usa o mix de saída do sistema (WASAPI loopback), sem microfone; pausa em silêncio.", zh: "仅读取系统播放混音（WASAPI 回环），不使用麦克风；静音时暂停。", es: "Usa la mezcla de salida del sistema (WASAPI loopback), sin micrófono; se pausa en silencio.", de: "Nutzt den System-Audiomix (WASAPI Loopback), nie das Mikrofon; pausiert bei Stille.", fr: "Utilise le mix de sortie système (WASAPI loopback), jamais le micro ; pause en silence.", tr: "Mikrofon yerine sistem ses karışımını (WASAPI loopback) kullanır; sessizlikte durur.", tw: "僅讀取系統輸出混音（WASAPI 回送），不使用麥克風；靜音時暫停。", ko: "마이크 없이 시스템 출력 믹스(WASAPI 루프백)만 사용하며 무음 시 멈춥니다.", uk: "Використовує системний мікс виведення (WASAPI loopback) без мікрофона; завмирає в тиші.", pl: "Używa miksu wyjściowego systemu (WASAPI loopback), bez mikrofonu; wstrzymuje się w ciszy.")
}

fn png_hint() -> &'static str {
    t!("Сохранение кадра в PNG доступно при открытом предпросмотре сцены в rs-explorer.", "PNG frame export requires an active scene preview in rs-explorer.", ar: "يتطلب حفظ الإطار بصيغة PNG فتح معاينة المشهد في rs-explorer.", ja: "PNG フレーム保存には rs-explorer のシーンプレビューが開いている必要があります。", pt: "Salvar quadro PNG requer uma prévia de cena aberta no rs-explorer.", zh: "保存 PNG 帧需要 rs-explorer 中的场景预览处于开启状态。", es: "Guardar fotograma PNG requiere una vista previa de escena abierta en rs-explorer.", de: "PNG-Frame-Export erfordert eine aktive Szenenvorschau in rs-explorer.", fr: "L’export PNG nécessite un aperçu de scène actif dans rs-explorer.", tr: "PNG kare kaydı için rs-explorer’da açık bir sahne önizlemesi gerekir.", tw: "儲存 PNG 影格需要 rs-explorer 中開啟作用中的場景預覽。", ko: "PNG 프레임 저장은 rs-explorer의 장면 미리보기가 열려 있어야 합니다.", uk: "Збереження кадру в PNG доступне за відкритого попереднього перегляду сцени в rs-explorer.", pl: "Zapis klatki PNG wymaga aktywnego podglądu sceny w rs-explorer.")
}

pub(super) fn rows(profile: &ln::Profile) -> Vec<Row> {
    if !profile.enabled {
        return Vec::new();
    }
    vec![
        Row::Header(heading().into()),
        Row::Switch(
            t!("Включить сцену на фоне", "Enable background scene", ar: "تفعيل المشهد في الخلفية", ja: "背景シーンを有効にする", pt: "Ativar cena de fundo", zh: "启用背景场景", es: "Activar escena de fondo", de: "Hintergrundszene aktivieren", fr: "Activer la scène en arrière-plan", tr: "Arka plan sahnesini aç", tw: "啟用背景場景", ko: "배경 장면 켜기", uk: "Увімкнути сцену на тлі", pl: "Włącz scenę w tle").into(),
            scene_on,
            Op::LunaSceneEnable,
        ),
        Row::Cycle(
            t!("Сцена", "Scene", ar: "المشهد", ja: "シーン", pt: "Cena", zh: "场景", es: "Escena", de: "Szene", fr: "Scène", tr: "Sahne", tw: "場景", ko: "장면", uk: "Сцена", pl: "Scena").into(),
            scene_id_value,
            Op::LunaSceneId,
        ),
        Row::Hint(
            Box::new(Row::Switch(
                t!("Реакция на системный звук", "React to system audio", ar: "التفاعل مع صوت النظام", ja: "システム音声に反応", pt: "Reagir ao áudio do sistema", zh: "响应系统音频", es: "Reaccionar al audio del sistema", de: "Auf Systemaudio reagieren", fr: "Réagir à l’audio système", tr: "Sistem sesine tepki ver", tw: "對系統音訊作出反應", ko: "시스템 오디오에 반응", uk: "Реакція на системний звук", pl: "Reaguj na dźwięk systemu").into(),
                scene_audio_on,
                Op::LunaSceneAudio,
            )),
            audio_hint().into(),
        ),
        Row::Cycle(
            t!("Лимит FPS", "FPS limit", ar: "حد FPS", ja: "FPS 上限", pt: "Limite de FPS", zh: "FPS 上限", es: "Límite de FPS", de: "FPS-Limit", fr: "Limite FPS", tr: "FPS sınırı", tw: "FPS 上限", ko: "FPS 제한", uk: "Ліміт FPS", pl: "Limit FPS").into(),
            scene_fps_value,
            Op::LunaSceneFps,
        ),
        Row::Cycle(
            t!("Цветовой режим", "Color mode", ar: "وضع الألوان", ja: "カラーモード", pt: "Modo de cor", zh: "色彩模式", es: "Modo de color", de: "Farbmodus", fr: "Mode de couleur", tr: "Renk modu", tw: "色彩模式", ko: "색상 모드", uk: "Колірний режим", pl: "Tryb kolorów").into(),
            scene_color_value,
            Op::LunaSceneColor,
        ),
        Row::Cycle(
            t!("Чувствительность", "Sensitivity", ar: "الحساسية", ja: "感度", pt: "Sensibilidade", zh: "灵敏度", es: "Sensibilidad", de: "Empfindlichkeit", fr: "Sensibilité", tr: "Hassasiyet", tw: "靈敏度", ko: "민감도", uk: "Чутливість", pl: "Czułość").into(),
            scene_sens_value,
            Op::LunaSceneSens,
        ),
        Row::Cycle(
            t!("Яркость", "Brightness", ar: "السطوع", ja: "明るさ", pt: "Brilho", zh: "亮度", es: "Brillo", de: "Helligkeit", fr: "Luminosité", tr: "Parlaklık", tw: "亮度", ko: "밝기", uk: "Яскравість", pl: "Jasność").into(),
            scene_bright_value,
            Op::LunaSceneBright,
        ),
        Row::Hint(
            Box::new(Row::Cycle(
                t!("Сохранить кадр в PNG", "Save frame to PNG", ar: "حفظ الإطار كـ PNG", ja: "フレームを PNG に保存", pt: "Salvar quadro em PNG", zh: "将帧保存为 PNG", es: "Guardar fotograma en PNG", de: "Frame als PNG speichern", fr: "Enregistrer l’image en PNG", tr: "Kareyi PNG kaydet", tw: "將影格儲存為 PNG", ko: "프레임을 PNG로 저장", uk: "Зберегти кадр у PNG", pl: "Zapisz klatkę do PNG").into(),
                String::new,
                Op::LunaSceneSavePng,
            )),
            png_hint().into(),
        ),
        Row::Cycle(
            t!("Сбросить сцену", "Reset scene", ar: "إعادة ضبط المشهد", ja: "シーンをリセット", pt: "Redefinir cena", zh: "重置场景", es: "Restablecer escena", de: "Szene zurücksetzen", fr: "Réinitialiser la scène", tr: "Sahneyi sıfırla", tw: "重設場景", ko: "장면 초기화", uk: "Скинути сцену", pl: "Resetuj scenę").into(),
            String::new,
            Op::LunaSceneReset,
        ),
    ]
}

fn apply_op_in(d: &Path, op: Op) -> std::io::Result<ExtendedScene> {
    if matches!(op, Op::LunaSceneReset) {
        return reset_extended_in(d);
    }
    let mut cfg = load_extended_in(d);
    match op {
        Op::LunaSceneEnable => cfg.base.target = if cfg.base.target == SceneTarget::Off { SceneTarget::Background } else { SceneTarget::Off },
        Op::LunaSceneId => cfg.base.scene_id = next_scene_id(cfg.base.scene_id),
        Op::LunaSceneAudio => cfg.audio_reactive = !cfg.audio_reactive,
        Op::LunaSceneFps => cfg.fps_limit = next_fps(cfg.fps_limit),
        Op::LunaSceneColor => cfg.base.color_mode = next_color_mode(cfg.base.color_mode),
        Op::LunaSceneSens => cfg.sensitivity_pct = next_sensitivity(cfg.sensitivity_pct),
        Op::LunaSceneBright => cfg.base.intensity_pct = next_brightness(cfg.base.intensity_pct),
        _ => return Ok(cfg),
    }
    save_extended_in(d, &cfg)?;
    Ok(cfg)
}

pub(crate) fn change(op: Op) {
    if !ln::enabled() { return; }
    if matches!(op, Op::LunaSceneSavePng) {
        note(png_hint().into());
        return;
    }
    let res = ln::dir().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA")).and_then(|d| apply_op_in(&d, op));
    match res {
        Ok(_) => ln::broadcast_cmd(ln::CMD_SCENE_RELOAD),
        Err(e) => note(tf!("Не удалось сохранить сцену: {}", "Could not save scene: {}", ar: "تعذّر حفظ المشهد: {}", ja: "シーンを保存できませんでした: {}", pt: "Não foi possível salvar a cena: {}", zh: "无法保存场景：{}", es: "No se pudo guardar la escena: {}", de: "Szene konnte nicht gespeichert werden: {}", fr: "Impossible d’enregistrer la scène : {}", tr: "Sahne kaydedilemedi: {}", tw: "無法儲存場景：{}", ko: "장면을 저장할 수 없습니다: {}", uk: "Не вдалося зберегти сцену: {}", pl: "Nie udało się zapisać sceny: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_cycling_covers_all_11_and_parameters() {
        let mut id = SceneId::Loop;
        for step in 1..=11 {
            assert_eq!(id.as_u8(), step);
            assert!(!scene_label(id).is_empty());
            id = next_scene_id(id);
        }
        assert_eq!(id, SceneId::Loop);
        assert_eq!(next_fps(15), 30);
        assert_eq!(next_fps(30), 60);
        assert_eq!(next_fps(60), 15);
        assert_eq!(next_sensitivity(50), 100);
        assert_eq!(next_sensitivity(100), 150);
        assert_eq!(next_sensitivity(150), 200);
        assert_eq!(next_sensitivity(200), 50);
        assert_eq!(next_brightness(50), 80);
        assert_eq!(next_brightness(80), 100);
        assert_eq!(next_brightness(100), 50);
        assert_eq!(next_brightness(70), 80);
        assert_eq!(next_color_mode(SceneColorMode::Accent), SceneColorMode::Album);
        assert_eq!(next_color_mode(SceneColorMode::Album), SceneColorMode::Dual);
        assert_eq!(next_color_mode(SceneColorMode::Dual), SceneColorMode::Accent);
    }

    #[test]
    fn extended_scene_roundtrips_and_stays_compatible_with_common_parser() {
        let d = std::env::temp_dir().join(format!("winrust-settings-luna-scene-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let init = ExtendedScene::default();
        save_extended_in(&d, &init).unwrap();
        let raw = std::fs::read_to_string(d.join(scenes::SCENE_FILE)).unwrap();
        assert_eq!(scenes::parse_scene(&raw), SceneConfig::default());
        assert!(raw.contains("audio_reactive=1") && raw.contains("fps_limit=30") && raw.contains("sensitivity_pct=100"));

        apply_op_in(&d, Op::LunaSceneEnable).unwrap();
        apply_op_in(&d, Op::LunaSceneId).unwrap();
        apply_op_in(&d, Op::LunaSceneAudio).unwrap();
        apply_op_in(&d, Op::LunaSceneFps).unwrap();
        apply_op_in(&d, Op::LunaSceneColor).unwrap();
        apply_op_in(&d, Op::LunaSceneSens).unwrap();
        apply_op_in(&d, Op::LunaSceneBright).unwrap();
        let got = load_extended_in(&d);
        assert_eq!(got.base.target, SceneTarget::Off);
        assert_eq!(got.base.scene_id, SceneId::Bars);
        assert_eq!(got.base.color_mode, SceneColorMode::Album);
        assert_eq!(got.base.intensity_pct, 80);
        assert!(!got.audio_reactive);
        assert_eq!((got.fps_limit, got.sensitivity_pct), (60, 150));

        assert_eq!(apply_op_in(&d, Op::LunaSceneReset).unwrap(), ExtendedScene::default());
        assert_eq!(load_extended_in(&d), ExtendedScene::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scene_rows_render_only_when_luna_enabled() {
        assert!(rows(&ln::Profile::default()).is_empty());
        let r = rows(&ln::Profile { enabled: true, ..ln::Profile::default() });
        assert_eq!(r.len(), 10);
        assert!(matches!(&r[0], Row::Header(h) if h == heading()));
        assert!(matches!(&r[3], Row::Hint(inner, h) if matches!(inner.as_ref(), Row::Switch(_, _, Op::LunaSceneAudio)) && h.contains("WASAPI")));
        assert!(matches!(&r[8], Row::Hint(inner, h) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::LunaSceneSavePng)) && h.contains("PNG")));
        assert!(matches!(&r[9], Row::Cycle(_, _, Op::LunaSceneReset)));
    }
}
