//! Wallpaper Engine compatibility clarity (C11): classifies Workshop items when Wallpaper Engine is absent.

use super::{Video, engine, grid, is_video, own, own_dir, pause_on, screen_text, speed_text, fit_text, volume_text};
use crate::*;
use std::path::{Component, Path, PathBuf};
use winrust_common::live_wallpaper::displays;

const APP_ID: &str = "431960";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkshopKind {
    Video,
    Scene,
    Web,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkshopClassified {
    pub(crate) title: String,
    pub(crate) kind: WorkshopKind,
    pub(crate) playable_video: Option<PathBuf>,
    pub(crate) preview: Option<PathBuf>,
    pub(crate) reason: &'static str,
}

#[derive(Clone, Default)]
pub(crate) struct FallbackScan {
    pub(crate) videos: Vec<Video>,
    pub(crate) unsupported_scenes: usize,
    pub(crate) unsupported_web: usize,
    pub(crate) unsupported_other: usize,
}

impl FallbackScan {
    pub(crate) fn unsupported_total(&self) -> usize {
        self.unsupported_scenes + self.unsupported_web + self.unsupported_other
    }
}

fn safe_inside_dir(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim().replace('/', r"\");
    if rel.is_empty() || rel.contains(':') || rel.starts_with('\\') {
        return None;
    }
    let p = Path::new(&rel);
    if !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let full = dir.join(p);
    full.is_file().then_some(full)
}

fn unsupported_scene_reason() -> &'static str {
    t!("Интерактивные сцены Workshop требуют Wallpaper Engine (встроенного стороннего движка нет)", "Interactive Workshop scenes require Wallpaper Engine (no embedded foreign engine)", ar: "تتطلب مشاهد Workshop التفاعلية Wallpaper Engine (لا يوجد محرك خارجي مدمج)", ja: "インタラクティブな Workshop シーンには Wallpaper Engine が必要です（外部エンジンは未内蔵）", pt: "Cenas interativas do Workshop exigem o Wallpaper Engine (sem motor externo embutido)", zh: "创意工坊交互场景需要 Wallpaper Engine（未内置第三方引擎）", es: "Las escenas interactivas del Workshop requieren Wallpaper Engine (sin motor externo integrado)", de: "Interaktive Workshop-Szenen erfordern Wallpaper Engine (keine fremde Engine integriert)", fr: "Les scènes interactives du Workshop nécessitent Wallpaper Engine (aucun moteur externe intégré)", tr: "Etkileşimli Workshop sahneleri Wallpaper Engine gerektirir (gömülü harici motor yok)", tw: "工作坊互動場景需要 Wallpaper Engine（未內建第三方引擎）", ko: "대화형 Workshop 장면은 Wallpaper Engine이 필요합니다(외부 엔진 미내장)", uk: "Інтерактивні сцени Workshop потребують Wallpaper Engine (вбудованого стороннього рушія немає)", pl: "Interaktywne sceny Workshop wymagają Wallpaper Engine (brak wbudowanego obcego silnika)")
}

fn unsupported_web_reason() -> &'static str {
    t!("Веб-обои Workshop требуют Wallpaper Engine (встроенного стороннего движка нет)", "Workshop web wallpapers require Wallpaper Engine (no embedded foreign engine)", ar: "تتطلب خلفيات الويب في Workshop برنامج Wallpaper Engine (لا يوجد محرك خارجي مدمج)", ja: "Workshop のウェブ壁紙には Wallpaper Engine が必要です（外部エンジンは未内蔵）", pt: "Papéis de parede web do Workshop exigem o Wallpaper Engine (sem motor externo embutido)", zh: "创意工坊网页壁纸需要 Wallpaper Engine（未内置第三方引擎）", es: "Los fondos web del Workshop requieren Wallpaper Engine (sin motor externo integrado)", de: "Workshop-Web-Hintergründe erfordern Wallpaper Engine (keine fremde Engine integriert)", fr: "Les fonds web du Workshop nécessitent Wallpaper Engine (aucun moteur externe intégré)", tr: "Workshop web duvar kâğıtları Wallpaper Engine gerektirir (gömülü harici motor yok)", tw: "工作坊網頁桌布需要 Wallpaper Engine（未內建第三方引擎）", ko: "Workshop 웹 배경 화면은 Wallpaper Engine이 필요합니다(외부 엔진 미내장)", uk: "Веб-шпалери Workshop потребують Wallpaper Engine (вбудованого стороннього рушія немає)", pl: "Tapety webowe Workshop wymagają Wallpaper Engine (brak wbudowanego obcego silnika)")
}

fn unsupported_other_reason() -> &'static str {
    t!("Этот тип обоев Workshop требует Wallpaper Engine", "This Workshop wallpaper type requires Wallpaper Engine", ar: "يتطلب نوع خلفية Workshop هذا برنامج Wallpaper Engine", ja: "この Workshop 壁紙の種類には Wallpaper Engine が必要です", pt: "Este tipo de papel de parede do Workshop exige o Wallpaper Engine", zh: "此创意工坊壁纸类型需要 Wallpaper Engine", es: "Este tipo de fondo del Workshop requiere Wallpaper Engine", de: "Dieser Workshop-Hintergrundtyp erfordert Wallpaper Engine", fr: "Ce type de fond Workshop nécessite Wallpaper Engine", tr: "Bu Workshop duvar kâğıdı türü Wallpaper Engine gerektirir", tw: "此工作坊桌布類型需要 Wallpaper Engine", ko: "이 Workshop 배경 화면 유형은 Wallpaper Engine이 필요합니다", uk: "Цей тип шпалер Workshop потребує Wallpaper Engine", pl: "Ten typ tapety Workshop wymaga Wallpaper Engine")
}

fn playable_video_reason() -> &'static str {
    t!("Видео Workshop воспроизводится через rs-wallpaper.exe", "Workshop video plays via rs-wallpaper.exe", ar: "يتم تشغيل فيديو Workshop عبر rs-wallpaper.exe", ja: "Workshop 動画は rs-wallpaper.exe で再生できます", pt: "Vídeo do Workshop reproduzido pelo rs-wallpaper.exe", zh: "创意工坊视频可通过 rs-wallpaper.exe 播放", es: "El vídeo del Workshop se reproduce con rs-wallpaper.exe", de: "Workshop-Video wird über rs-wallpaper.exe abgespielt", fr: "La vidéo du Workshop est lue via rs-wallpaper.exe", tr: "Workshop videosu rs-wallpaper.exe ile oynatılır", tw: "工作坊影片可透過 rs-wallpaper.exe 播放", ko: "Workshop 동영상은 rs-wallpaper.exe로 재생됩니다", uk: "Відео Workshop відтворюється через rs-wallpaper.exe", pl: "Wideo Workshop jest odtwarzane przez rs-wallpaper.exe")
}

fn unsupported_video_reason() -> &'static str {
    t!("Файл видео не найден или формат не поддерживается (нужен mp4/m4v/mov/wmv)", "Video file missing or unsupported format (needs mp4/m4v/mov/wmv)", ar: "ملف الفيديو مفقود أو الصيغة غير مدعومة (يلزم mp4/m4v/mov/wmv)", ja: "動画ファイルがないか非対応形式です（mp4/m4v/mov/wmv が必要）", pt: "Arquivo de vídeo ausente ou formato não suportado (mp4/m4v/mov/wmv)", zh: "视频文件缺失或格式不受支持（需要 mp4/m4v/mov/wmv）", es: "Falta el archivo de vídeo o el formato no es compatible (mp4/m4v/mov/wmv)", de: "Videodatei fehlt oder nicht unterstütztes Format (mp4/m4v/mov/wmv)", fr: "Fichier vidéo absent ou format non pris en charge (mp4/m4v/mov/wmv)", tr: "Video dosyası eksik veya format desteklenmiyor (mp4/m4v/mov/wmv)", tw: "找不到影片檔案或格式不支援（需要 mp4/m4v/mov/wmv）", ko: "동영상 파일이 없거나 지원되지 않는 형식입니다(mp4/m4v/mov/wmv 필요)", uk: "Файл відео відсутній або формат не підтримується (потрібен mp4/m4v/mov/wmv)", pl: "Brak pliku wideo lub nieobsługiwany format (wymagany mp4/m4v/mov/wmv)")
}

/// Pure classifier for a Wallpaper Engine Workshop project folder.
pub(crate) fn classify_workshop_item(dir: &Path, kind_raw: &str, file_rel: Option<&str>, preview_rel: Option<&str>, title_raw: Option<&str>) -> Option<WorkshopClassified> {
    let kind_norm = kind_raw.trim().to_ascii_lowercase();
    if kind_norm.is_empty() {
        return None;
    }
    let title = title_raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let preview = preview_rel.and_then(|r| safe_inside_dir(dir, r));
    match kind_norm.as_str() {
        "video" => {
            let playable_video = file_rel.and_then(|r| safe_inside_dir(dir, r)).filter(|p| is_video(p));
            let reason = if playable_video.is_some() { playable_video_reason() } else { unsupported_video_reason() };
            Some(WorkshopClassified { title, kind: WorkshopKind::Video, playable_video, preview, reason })
        }
        "scene" => Some(WorkshopClassified { title, kind: WorkshopKind::Scene, playable_video: None, preview, reason: unsupported_scene_reason() }),
        "web" => Some(WorkshopClassified { title, kind: WorkshopKind::Web, playable_video: None, preview, reason: unsupported_web_reason() }),
        _ => Some(WorkshopClassified { title, kind: WorkshopKind::Other, playable_video: None, preview, reason: unsupported_other_reason() }),
    }
}

/// Reads `project.json` in `dir` and classifies the Workshop item.
pub(crate) fn classify_workshop_dir(dir: &Path) -> Option<WorkshopClassified> {
    use windows::core::HSTRING;
    let obj = engine::json(&dir.join("project.json"))?;
    let get = |k: &str| obj.GetNamedString(&HSTRING::from(k)).ok().map(|s| s.to_string());
    let kind_raw = get("type")?;
    classify_workshop_item(dir, &kind_raw, get("file").as_deref(), get("preview").as_deref(), get("title").as_deref())
}

/// Scans Steam Workshop `431960` content directories for playable videos and counts unsupported interactive items.
pub(crate) fn scan_workshop_dirs(dirs: &[PathBuf]) -> FallbackScan {
    let mut scan = FallbackScan::default();
    for root in dirs {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_dir() { continue; }
            let Some(item) = classify_workshop_dir(&path) else { continue; };
            match item.kind {
                WorkshopKind::Video => {
                    if let Some(video_path) = item.playable_video {
                        let preview = item.preview.or_else(|| Some(video_path.clone()));
                        scan.videos.push(Video { title: item.title, path: video_path.to_string_lossy().into_owned(), preview });
                    } else {
                        scan.unsupported_other += 1;
                    }
                }
                WorkshopKind::Scene => scan.unsupported_scenes += 1,
                WorkshopKind::Web => scan.unsupported_web += 1,
                WorkshopKind::Other => scan.unsupported_other += 1,
            }
        }
    }
    scan.videos.sort_by_key(|v| v.title.to_lowercase());
    scan
}

fn steam_workshop_dirs() -> Vec<PathBuf> {
    engine::steam_libraries().into_iter().map(|l| PathBuf::from(format!(r"{l}\steamapps\workshop\content\{APP_ID}"))).collect()
}

fn unsupported_summary(scan: &FallbackScan) -> String {
    let total = scan.unsupported_total();
    tf!(
        "{} шт. (сцены: {}, веб: {}) требуют Wallpaper Engine — встроенного стороннего движка нет",
        "{} item(s) (scenes: {}, web: {}) require Wallpaper Engine — no embedded foreign engine",
        ar: "{} عنصر (مشاهد: {}، ويب: {}) يتطلب Wallpaper Engine — لا يوجد محرك خارجي مدمج",
        ja: "{} 件（シーン: {}、ウェブ: {}）には Wallpaper Engine が必要です（外部エンジン未内蔵）",
        pt: "{} item(ns) (cenas: {}, web: {}) exigem Wallpaper Engine — sem motor externo embutido",
        zh: "{} 项（场景：{}，网页：{}）需要 Wallpaper Engine（未内置第三方引擎）",
        es: "{} elemento(s) (escenas: {}, web: {}) requieren Wallpaper Engine — sin motor externo integrado",
        de: "{} Element(e) (Szenen: {}, Web: {}) erfordern Wallpaper Engine — keine fremde Engine integriert",
        fr: "{} élément(s) (scènes : {}, web : {}) nécessitent Wallpaper Engine — aucun moteur externe intégré",
        tr: "{} öğe (sahne: {}, web: {}) Wallpaper Engine gerektirir — gömülü harici motor yok",
        tw: "{} 個項目（場景：{}，網頁：{}）需要 Wallpaper Engine（未內建第三方引擎）",
        ko: "{}개 항목(장면: {}, 웹: {})은 Wallpaper Engine이 필요합니다(외부 엔진 미내장)",
        uk: "{} шт. (сцени: {}, веб: {}) потребують Wallpaper Engine — вбудованого стороннього рушія немає",
        pl: "{} elem. (sceny: {}, web: {}) wymaga Wallpaper Engine — brak wbudowanego obcego silnika",
        total, scan.unsupported_scenes, scan.unsupported_web
    )
}

fn build_no_engine_rows(mut rows: Vec<Row>, own_videos: Vec<Video>, scan: FallbackScan) -> Vec<Row> {
    let has_playable = !own_videos.is_empty() || !scan.videos.is_empty();
    if !has_playable {
        rows.push(Row::Info(
            t!("Видео", "Videos", ar: "مقاطع الفيديو", ja: "動画", pt: "Vídeos", zh: "视频", es: "Vídeos", de: "Videos", fr: "Vidéos", tr: "Videolar", tw: "影片", ko: "동영상", uk: "Відео", pl: "Wideo").into(),
            t!("пока нет", "none yet", ar: "لا شيء بعد", ja: "まだありません", pt: "nenhum ainda", zh: "暂无", es: "todavía ninguno", de: "noch keine", fr: "aucune pour l’instant", tr: "henüz yok", tw: "尚無", ko: "아직 없음", uk: "поки немає", pl: "brak").into(),
        ));
    } else {
        if displays().len() > 1 {
            rows.push(Row::Cycle(t!("Экран", "Display", ar: "العرض", ja: "ディスプレイ", pt: "Tela", zh: "显示器", es: "Pantalla", de: "Bildschirm", fr: "Écran", tr: "Ekran", tw: "顯示器", ko: "디스플레이", uk: "Екран", pl: "Ekran").into(), screen_text, Op::LiveScreen));
        }
        rows.extend([
            Row::Cycle(t!("Громкость", "Volume", ar: "مستوى الصوت", ja: "音量", pt: "Volume", zh: "音量", es: "Volumen", de: "Lautstärke", fr: "Volume", tr: "Ses düzeyi", tw: "音量", ko: "볼륨", uk: "Гучність", pl: "Głośność").into(), volume_text, Op::LiveVolume),
            Row::Cycle(t!("Скорость", "Speed", ar: "السرعة", ja: "速度", pt: "Velocidade", zh: "速度", es: "Velocidad", de: "Geschwindigkeit", fr: "Vitesse", tr: "Hız", tw: "速度", ko: "속도", uk: "Швидкість", pl: "Szybkość").into(), speed_text, Op::LiveSpeed),
            Row::Cycle(t!("Размещение", "Placement", ar: "الموضع", ja: "表示方法", pt: "Ajuste", zh: "契合度", es: "Ajuste", de: "Anpassung", fr: "Ajustement", tr: "Yerleşim", tw: "顯示方式", ko: "맞춤 방식", uk: "Розміщення", pl: "Dopasowanie").into(), fit_text, Op::LiveFit),
            Row::Switch(t!("Пауза в играх и на весь экран", "Pause in games and fullscreen", ar: "الإيقاف المؤقت في الألعاب وملء الشاشة", ja: "ゲームと全画面表示中は一時停止", pt: "Pausar em jogos e tela cheia", zh: "游戏和全屏时暂停", es: "Pausar en juegos y pantalla completa", de: "Bei Spielen und Vollbild anhalten", fr: "Pause en jeu et en plein écran", tr: "Oyunlarda ve tam ekranda duraklat", tw: "遊戲與全螢幕時暫停", ko: "게임 및 전체 화면에서 일시 중지", uk: "Пауза в іграх і на весь екран", pl: "Wstrzymuj w grach i na pełnym ekranie").into(), pause_on, Op::LivePause),
            Row::Item(t!("Выключить живые обои", "Turn live wallpaper off", ar: "إيقاف تشغيل الخلفية الحية", ja: "ライブ壁紙をオフにする", pt: "Desativar plano de fundo animado", zh: "关闭动态壁纸", es: "Desactivar el fondo animado", de: "Live-Hintergrund ausschalten", fr: "Désactiver le fond animé", tr: "Canlı duvar kâğıdını kapat", tw: "關閉動態桌布", ko: "라이브 배경 화면 끄기", uk: "Вимкнути живі шпалери", pl: "Wyłącz żywą tapetę").into(), String::new(), Cmd::LiveOff),
        ]);
        if !own_videos.is_empty() {
            grid(&mut rows, own_videos);
        }
        if !scan.videos.is_empty() {
            rows.push(Row::Header(t!("Steam Workshop (видео)", "Steam Workshop (video)", ar: "Steam Workshop (فيديو)", ja: "Steam ワークショップ（動画）", pt: "Steam Workshop (vídeo)", zh: "Steam 创意工坊（视频）", es: "Steam Workshop (vídeo)", de: "Steam Workshop (Video)", fr: "Steam Workshop (vidéo)", tr: "Steam Workshop (video)", tw: "Steam 工作坊（影片）", ko: "Steam 창작마당(동영상)", uk: "Steam Workshop (відео)", pl: "Steam Workshop (wideo)").into()));
            grid(&mut rows, scan.videos.clone());
        }
    }
    if scan.unsupported_total() > 0 {
        rows.push(Row::Info(
            t!("Несовместимые элементы Workshop", "Unsupported Workshop items", ar: "عناصر Workshop غير المدعومة", ja: "非対応の Workshop 項目", pt: "Itens não suportados do Workshop", zh: "不兼容的创意工坊项目", es: "Elementos no compatibles del Workshop", de: "Nicht unterstützte Workshop-Elemente", fr: "Éléments Workshop non compatibles", tr: "Desteklenmeyen Workshop öğeleri", tw: "不支援的工作坊項目", ko: "지원되지 않는 Workshop 항목", uk: "Несумісні елементи Workshop", pl: "Nieobsługiwane elementy Workshop").into(),
            unsupported_summary(&scan),
        ));
    }
    rows
}

/// Builds the Live Wallpapers section when Wallpaper Engine is not installed.
pub(super) fn no_engine_rows(rows: Vec<Row>) -> Vec<Row> {
    let own_videos = own_dir().map(|d| own(&d)).unwrap_or_default();
    let scan = scan_workshop_dirs(&steam_workshop_dirs());
    build_no_engine_rows(rows, own_videos, scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c11_classifies_video_playable_and_scene_web_unsupported() {
        let base = std::env::temp_dir().join(format!("winrust-live-c11-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vid_dir = base.join("100");
        let scene_dir = base.join("200");
        let web_dir = base.join("300");
        let bad_vid_dir = base.join("400");
        let preset_dir = base.join("500");
        for d in [&vid_dir, &scene_dir, &web_dir, &bad_vid_dir, &preset_dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(vid_dir.join("loop.mp4"), b"v").unwrap();
        std::fs::write(vid_dir.join("preview.jpg"), b"p").unwrap();
        std::fs::write(vid_dir.join("project.json"), r#"{"type":"video","file":"loop.mp4","preview":"preview.jpg","title":"Ocean"}"#).unwrap();
        std::fs::write(scene_dir.join("project.json"), r#"{"type":"scene","file":"scene.json","title":"Neon City"}"#).unwrap();
        std::fs::write(web_dir.join("project.json"), r#"{"type":"web","file":"index.html","title":"Web Clock"}"#).unwrap();
        std::fs::write(bad_vid_dir.join("project.json"), r#"{"type":"video","file":"..\\loop.mp4","title":"Traversal"}"#).unwrap();
        std::fs::write(preset_dir.join("project.json"), r#"{"type":"","title":"Preset"}"#).unwrap();

        let v = classify_workshop_dir(&vid_dir).unwrap();
        assert_eq!((v.kind, v.title.as_str(), v.playable_video.is_some(), v.preview.is_some()), (WorkshopKind::Video, "Ocean", true, true));
        assert!(v.reason.contains("rs-wallpaper.exe"));

        let s = classify_workshop_dir(&scene_dir).unwrap();
        assert_eq!((s.kind, s.playable_video), (WorkshopKind::Scene, None));
        assert!(s.reason.contains("Wallpaper Engine"));

        let w = classify_workshop_dir(&web_dir).unwrap();
        assert_eq!((w.kind, w.playable_video), (WorkshopKind::Web, None));
        assert!(w.reason.contains("Wallpaper Engine"));

        let bad = classify_workshop_dir(&bad_vid_dir).unwrap();
        assert_eq!((bad.kind, bad.playable_video), (WorkshopKind::Video, None));

        assert!(classify_workshop_dir(&preset_dir).is_none());

        let scan = scan_workshop_dirs(&[base.clone()]);
        assert_eq!(scan.videos.len(), 1);
        assert_eq!(scan.videos[0].title, "Ocean");
        assert_eq!((scan.unsupported_scenes, scan.unsupported_web, scan.unsupported_other), (1, 1, 1));

        let rows = build_no_engine_rows(vec![], vec![], scan);
        assert!(rows.iter().any(|r| matches!(r, Row::Walls(vs, 0) if vs.iter().any(|x| x.title == "Ocean"))));
        assert!(rows.iter().any(|r| matches!(r, Row::Info(_, msg) if msg.contains("Wallpaper Engine") && msg.contains('3'))));
        let _ = std::fs::remove_dir_all(&base);
    }
}
