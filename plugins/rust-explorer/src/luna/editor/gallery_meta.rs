//! Widget Gallery catalog entries, categories, search filtering, and aspect-ratio metadata.
use winrust_common::{luna::{WidgetInstance, WidgetKind}, t};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    All,
    Hidden,
    Photo,
    Productivity,
    Media,
    System,
}

impl Category {
    pub(crate) const ALL: [Category; 6] = [
        Self::All, Self::Hidden, Self::Photo, Self::Productivity, Self::Media, Self::System,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => t!("Все", "All", tw: "全部"),
            Self::Hidden => t!("Скрытые", "Hidden", tw: "已隱藏"),
            Self::Photo => t!("Фото", "Photos", tw: "照片"),
            Self::Productivity => t!("Продуктивность", "Productivity", tw: "生產力"),
            Self::Media => t!("Медиа", "Media", tw: "媒體"),
            Self::System => t!("Система", "System", tw: "系統"),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GalleryItem {
    pub(crate) kind: WidgetKind,
    pub(crate) title: String,
    pub(crate) hint: String,
    pub(crate) sizes: &'static [(u8, u8)],
    pub(crate) restore_id: Option<String>,
}

pub(crate) fn kind_title(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Photo => t!("Фото", "Photo", tw: "照片"),
        WidgetKind::Notes => t!("Заметки", "Notes", tw: "記事"),
        WidgetKind::CpuMemory => t!("ЦП и память", "CPU & Memory", tw: "CPU 與記憶體"),
        WidgetKind::Timer => t!("Таймер", "Timer", tw: "計時器"),
        WidgetKind::Lyrics => t!("Текст песни", "Lyrics", tw: "歌詞"),
        WidgetKind::Month => t!("Календарь", "Calendar", tw: "月曆"),
        WidgetKind::Forecast => t!("Погода", "Weather", tw: "天氣"),
        WidgetKind::NowPlaying => t!("Сейчас играет", "Now Playing", tw: "現正播放"),
        WidgetKind::Clock => t!("Часы", "Clock", tw: "時鐘"),
        WidgetKind::AnalogClock => t!("Стрелочные часы", "Analog Clock", tw: "類比時鐘"),
        WidgetKind::RecordPlayer => t!("Пластинка", "Record Player", tw: "黑膠唱機"),
        WidgetKind::Cover => t!("Обложка", "Cover", tw: "封面"),
        WidgetKind::Spectrum => t!("Спектр", "Spectrum", tw: "頻譜"),
        WidgetKind::Custom => t!("Конструктор", "Custom", tw: "自訂"),
        WidgetKind::Event => t!("Событие", "Event", tw: "活動"),
        WidgetKind::Devices => t!("Устройства", "Devices", tw: "裝置"),
    }
}

fn kind_category(kind: WidgetKind) -> Category {
    match kind {
        WidgetKind::Photo | WidgetKind::Cover => Category::Photo,
        WidgetKind::Notes | WidgetKind::Timer | WidgetKind::Month | WidgetKind::Custom | WidgetKind::Event => Category::Productivity,
        WidgetKind::Lyrics | WidgetKind::NowPlaying | WidgetKind::RecordPlayer | WidgetKind::Spectrum => Category::Media,
        WidgetKind::CpuMemory | WidgetKind::Forecast | WidgetKind::Clock | WidgetKind::AnalogClock | WidgetKind::Devices => Category::System,
    }
}

fn kind_hint(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Photo => t!("Локальное изображение · оффлайн", "Local image · offline", tw: "本機圖片 · 離線"),
        WidgetKind::Notes => t!("Локальные заметки · оффлайн", "Local notes · offline", tw: "本機記事 · 離線"),
        WidgetKind::CpuMemory => t!("Системные датчики · оффлайн", "System sensors · offline", tw: "系統感測器 · 離線"),
        WidgetKind::Timer => t!("Локальный таймер · оффлайн", "Local timer · offline", tw: "本機計時器 · 離線"),
        WidgetKind::Lyrics => t!("Тексты · синхронизация плеера", "Lyrics · player sync", tw: "歌詞 · 播放器同步"),
        WidgetKind::Month => t!("Текущий месяц · оффлайн", "Current month · offline", tw: "當月日曆 · 離線"),
        WidgetKind::Forecast => t!("Нужен город · Open-Meteo", "Needs city · Open-Meteo", tw: "需要城市 · Open-Meteo"),
        WidgetKind::NowPlaying => t!("Медиасессия Windows", "Windows media session", tw: "Windows 媒體工作階段"),
        WidgetKind::Clock => t!("Локальное время · оффлайн", "Local time · offline", tw: "本機時間 · 離線"),
        WidgetKind::AnalogClock => t!("Аналоговый циферблат · оффлайн", "Analog dial · offline", tw: "類比錶盤 · 離線"),
        WidgetKind::RecordPlayer => t!("Медиасессия Windows", "Windows media session", tw: "Windows 媒體工作階段"),
        WidgetKind::Cover => t!("Обложка трека · медиасессия", "Track cover · media session", tw: "曲目封面 · 媒體工作階段"),
        WidgetKind::Spectrum => t!("Аудиоспектр · WASAPI loopback", "Audio spectrum · WASAPI loopback", tw: "音訊頻譜 · WASAPI 迴路"),
        WidgetKind::Custom => t!("Свой шаблон · до 32 слоёв", "Custom template · up to 32 layers", tw: "自訂範本 · 最多 32 圖層"),
        WidgetKind::Event => t!("Обратный отсчёт до даты", "Countdown to date", tw: "日期倒數"),
        WidgetKind::Devices => t!("Батарея и питание · оффлайн", "Battery & power · offline", tw: "電池與電源 · 離線"),
    }
}

pub(crate) fn size_badge(w: u8, h: u8) -> &'static str {
    match (w, h) {
        (1, 1) => "S · 1×1",
        (2, 1) => "M · 2×1",
        (2, 2) => "L · 2×2",
        _ => "S",
    }
}

pub(crate) fn catalog(widgets: &[WidgetInstance], cat: Category, query: &str) -> Vec<GalleryItem> {
    let q = query.trim().to_lowercase();
    let matches_q = |title: &str, hint: &str| {
        q.is_empty() || title.to_lowercase().contains(&q) || hint.to_lowercase().contains(&q)
    };
    let mut out = Vec::new();
    if cat == Category::Hidden {
        for w in widgets.iter().filter(|w| !w.visible) {
            let base = if w.title.is_empty() { kind_title(w.kind).to_string() } else { w.title.clone() };
            let title = format!("{base} ({})", w.id);
            let hint = if !w.asset_id.is_empty() {
                t!("Скрыт · фото и кадрирование сохранены", "Hidden · photo and crop preserved", tw: "已隱藏 · 已保留照片與裁切").to_string()
            } else {
                t!("Скрытый виджет · восстановить", "Hidden widget · restore", tw: "已隱藏微件 · 復原").to_string()
            };
            if matches_q(&title, &hint) {
                out.push(GalleryItem {
                    kind: w.kind,
                    title,
                    hint,
                    sizes: &[(1, 1)], // placeholder; UI shows restore pill for hidden items
                    restore_id: Some(w.id.clone()),
                });
            }
        }
        return out;
    }

    const ALL_KINDS: [WidgetKind; 16] = [
        WidgetKind::Photo, WidgetKind::Cover, WidgetKind::Notes, WidgetKind::Timer, WidgetKind::Month,
        WidgetKind::Event, WidgetKind::Custom, WidgetKind::Lyrics, WidgetKind::NowPlaying,
        WidgetKind::RecordPlayer, WidgetKind::Spectrum, WidgetKind::CpuMemory, WidgetKind::Forecast,
        WidgetKind::Clock, WidgetKind::AnalogClock, WidgetKind::Devices,
    ];
    for kind in ALL_KINDS {
        let kc = kind_category(kind);
        if cat != Category::All && kc != cat { continue; }
        let title = kind_title(kind);
        let hint = kind_hint(kind);
        if matches_q(title, hint) {
            out.push(GalleryItem {
                kind, title: title.to_string(), hint: hint.to_string(),
                sizes: kind.allowed_sizes(), restore_id: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::luna::Anchor;

    #[test]
    fn hidden_filter_returns_hidden_widgets_and_search_matches_titles() {
        let mut hidden = WidgetInstance::new("angel", WidgetKind::Photo, Anchor::Left, 0, 0, 2, 2);
        hidden.visible = false;
        hidden.asset_id = "abc.jpg".into();
        let list = catalog(&[hidden], Category::Hidden, "");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].restore_id.as_deref(), Some("angel"));
        assert!(!catalog(&[], Category::Media, "").is_empty());
        assert!(catalog(&[], Category::All, "").iter().any(|it| it.kind == WidgetKind::Cover));
        assert!(catalog(&[], Category::All, "").iter().any(|it| it.kind == WidgetKind::Spectrum));
        assert!(catalog(&[], Category::All, "").iter().any(|it| it.kind == WidgetKind::Custom));
        assert!(catalog(&[], Category::All, "").iter().any(|it| it.kind == WidgetKind::Event));
        assert!(catalog(&[], Category::All, "").iter().any(|it| it.kind == WidgetKind::Devices));
        assert!(catalog(&[], Category::All, "zzz-no-match-zzz").is_empty());
    }
}
