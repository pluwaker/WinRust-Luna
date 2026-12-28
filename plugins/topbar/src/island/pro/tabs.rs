//! Top tab strip & shared layout constants for the 7-tab Island Pro Dashboard (no AI Chat!).

use super::super::*;
use super::wave::*;

pub(super) const DASH_W: f32 = 640.0;
pub(super) const DASH_H: f32 = 318.0;
pub(super) const TAB_BAR_H: i32 = 38;
pub(super) const PAD: i32 = 14;

/// Exactly 7 tabs per `islandapp.pro` trimmed spec (NO AI Chat!).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Home = 0,
    Clipboard = 1,
    Shelf = 2,
    Text = 3,
    Note = 4,
    Weather = 5,
    Controls = 6,
}

impl Tab {
    pub(super) const ALL: [Tab; 7] = [
        Tab::Home,
        Tab::Clipboard,
        Tab::Shelf,
        Tab::Text,
        Tab::Note,
        Tab::Weather,
        Tab::Controls,
    ];

    pub(super) fn label(self, shelf_count: usize) -> String {
        match self {
            Tab::Home => t!("Главная", "Home", ar: "الرئيسية", ja: "ホーム", pt: "Início", zh: "主页", es: "Inicio", de: "Start", fr: "Accueil", tr: "Ana", tw: "首頁", uk: "Головна", pl: "Główna").to_string(),
            Tab::Clipboard => t!("Буфер", "Clipboard", ar: "الحافظة", ja: "クリップ", pt: "Área", zh: "剪贴板", es: "Portap.", de: "Ablage", fr: "Presse", tr: "Pano", tw: "剪貼簿", uk: "Буфер", pl: "Schowek").to_string(),
            Tab::Shelf => {
                let base = t!("Полка", "Shelf", ar: "الرف", ja: "シェルフ", pt: "Pratel.", zh: "置物架", es: "Estante", de: "Ablage", fr: "Étagère", tr: "Raf", tw: "置物架", uk: "Полиця", pl: "Półka");
                if shelf_count > 0 { format!("{base} [{shelf_count}]") } else { base.to_string() }
            }
            Tab::Text => t!("Текст", "Text", ar: "نص", ja: "テキスト", pt: "Texto", zh: "文本", es: "Texto", de: "Text", fr: "Texte", tr: "Metin", tw: "文字", uk: "Текст", pl: "Tekst").to_string(),
            Tab::Note => t!("Заметки", "Note", ar: "ملاحظات", ja: "メモ", pt: "Notas", zh: "笔记", es: "Notas", de: "Notizen", fr: "Notes", tr: "Notlar", tw: "筆記", uk: "Нотатки", pl: "Notatki").to_string(),
            Tab::Weather => t!("Погода", "Weather", ar: "الطقس", ja: "天気", pt: "Clima", zh: "天气", es: "Tiempo", de: "Wetter", fr: "Météo", tr: "Hava", tw: "天氣", uk: "Погода", pl: "Pogoda").to_string(),
            Tab::Controls => t!("Управление", "Controls", ar: "التحكم", ja: "操作", pt: "Controles", zh: "控制", es: "Control", de: "Steuer.", fr: "Contrôles", tr: "Denetim", tw: "控制", uk: "Керування", pl: "Panel").to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TopHit {
    Tab(Tab),
    Pin,
    Settings,
}

pub(super) fn top_hits(w: i32, top_pad: i32) -> Vec<(RECT, TopHit)> {
    let mut out = Vec::with_capacity(9);
    let y0 = top_pad + sc(6);
    let y1 = top_pad + sc(TAB_BAR_H - 6);
    let settings_r = RECT { left: w - sc(34), top: y0, right: w - sc(10), bottom: y1 };
    let pin_r = RECT { left: settings_r.left - sc(28), top: y0, right: settings_r.left - sc(4), bottom: y1 };
    out.push((pin_r, TopHit::Pin));
    out.push((settings_r, TopHit::Settings));
    let avail = (pin_r.left - sc(18)).max(sc(200));
    let tw = avail / Tab::ALL.len() as i32;
    for (i, &tab) in Tab::ALL.iter().enumerate() {
        let x0 = sc(12) + i as i32 * tw;
        out.push((RECT { left: x0, top: y0, right: x0 + tw - sc(2), bottom: y1 }, TopHit::Tab(tab)));
    }
    out
}

pub(super) fn content_rect(w: i32, h: i32, top_pad: i32) -> RECT {
    RECT {
        left: sc(PAD),
        top: top_pad + sc(TAB_BAR_H + 6),
        right: w - sc(PAD),
        bottom: h - sc(18),
    }
}

pub(super) unsafe fn draw_tab_bar(
    dc: HDC,
    w: i32,
    top_pad: i32,
    active: Tab,
    shelf_count: usize,
    pinned: bool,
    fonts: &Fonts,
    accent: u32,
) {
    let hits = top_hits(w, top_pad);
    for (r, th) in hits {
        match th {
            TopHit::Tab(tab) => {
                let is_on = tab == active;
                if is_on {
                    round_fill(dc, r, CARD_ALT, sc(16) as f32);
                    let ul = RECT { left: r.left + sc(12), top: r.bottom - sc(2).max(2), right: r.right - sc(12), bottom: r.bottom };
                    round_fill(dc, ul, accent, sc(2) as f32);
                }
                SelectObject(dc, if is_on { fonts.semi } else { fonts.small });
                text(dc, &tab.label(shelf_count), r, if is_on { FG_WHITE } else { FG_DIM }, DT_CENTER);
            }
            TopHit::Pin => {
                if pinned {
                    round_fill(dc, r, mix(OLED_BG, accent, 0.30), sc(14) as f32);
                }
                SelectObject(dc, fonts.glyph);
                text(dc, if pinned { "\u{E840}" } else { "\u{E718}" }, r, if pinned { accent } else { FG_DIM }, DT_CENTER);
            }
            TopHit::Settings => {
                SelectObject(dc, fonts.glyph);
                text(dc, "\u{E713}", r, FG_DIM, DT_CENTER);
            }
        }
    }
    let sep = RECT { left: sc(PAD), top: top_pad + sc(TAB_BAR_H), right: w - sc(PAD), bottom: top_pad + sc(TAB_BAR_H) + 1 };
    round_fill(dc, sep, CARD_LINE, 1.0);
}
