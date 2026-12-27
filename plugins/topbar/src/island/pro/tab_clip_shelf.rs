//! Tabs 2 (`Clipboard`) and 3 (`Shelf`) for Island Pro Dashboard.

use super::super::*;
use super::wave::*;
use winrust_common::luna::island_state::ShelfItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClipHit {
    Search,
    Clear,
    Row(usize), // index into visible snapshot
    Pin(usize), // index into visible snapshot
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShelfHit {
    Dropzone,
    DragAll,
    Clear,
    Card(usize),
    Remove(usize),
}

pub(super) fn clip_hits(area: RECT, rows: usize, scroll: usize) -> Vec<(RECT, ClipHit)> {
    let mut out = Vec::new();
    let bar_h = sc(30);
    let clear_r = RECT { left: area.right - sc(78), top: area.top, right: area.right, bottom: area.top + bar_h };
    let search_r = RECT { left: area.left, top: area.top, right: clear_r.left - sc(8), bottom: area.top + bar_h };
    out.push((search_r, ClipHit::Search));
    out.push((clear_r, ClipHit::Clear));
    let list_top = area.top + bar_h + sc(8);
    let rh = sc(36);
    let gap = sc(6);
    let visible = ((area.bottom - list_top) / (rh + gap)).max(1) as usize;
    for slot in 0..visible {
        let i = scroll + slot;
        if i >= rows { break; }
        let y = list_top + slot as i32 * (rh + gap);
        let row = RECT { left: area.left, top: y, right: area.right, bottom: y + rh };
        let pin = RECT { left: row.right - sc(32), top: row.top + sc(4), right: row.right - sc(4), bottom: row.bottom - sc(4) };
        out.push((pin, ClipHit::Pin(i)));
        out.push((RECT { right: pin.left - sc(4), ..row }, ClipHit::Row(i)));
    }
    out
}

pub(super) unsafe fn draw_clipboard(
    dc: HDC,
    area: RECT,
    query: &str,
    search_focused: bool,
    scroll: usize,
    fonts: &Fonts,
    accent: u32,
) {
    let rows = crate::hist::pro_snapshot(query);
    let bar_h = sc(30);
    let clear_r = RECT { left: area.right - sc(78), top: area.top, right: area.right, bottom: area.top + bar_h };
    let search_r = RECT { left: area.left, top: area.top, right: clear_r.left - sc(8), bottom: area.top + bar_h };
    draw_card(dc, search_r, CARD_BG, if search_focused { accent } else { CARD_LINE }, sc(14) as f32);
    SelectObject(dc, fonts.glyph);
    text(dc, "\u{E721}", RECT { left: search_r.left + sc(8), top: search_r.top, right: search_r.left + sc(28), bottom: search_r.bottom }, FG_DIM, DT_CENTER);
    SelectObject(dc, fonts.small);
    let ph = t!("Поиск в буфере…", "Search clipboard…", ar: "ابحث في الحافظة…", ja: "履歴を検索…", pt: "Buscar…", zh: "搜索剪贴板…", es: "Buscar…", de: "Suchen…", fr: "Rechercher…", tr: "Ara…", tw: "搜尋剪貼簿…", uk: "Пошук у буфері…", pl: "Szukaj…");
    let shown_q = if query.is_empty() { ph } else { query };
    text(dc, shown_q, RECT { left: search_r.left + sc(30), top: search_r.top, right: search_r.right - sc(10), bottom: search_r.bottom }, if query.is_empty() { FG_DIM } else { FG_WHITE }, DT_LEFT);

    draw_card(dc, clear_r, CARD_ALT, CARD_LINE, sc(14) as f32);
    let clr = t!("Очистить", "Clear", ar: "مسح", ja: "消去", pt: "Limpar", zh: "清空", es: "Limpiar", de: "Leeren", fr: "Effacer", tr: "Temizle", tw: "清除", uk: "Очистити", pl: "Wyczyść");
    text(dc, clr, clear_r, FG_DIM, DT_CENTER);

    let list_top = area.top + bar_h + sc(8);
    if rows.is_empty() {
        let empty = t!("История буфера пуста — клик вставит, Shift+клик скопирует", "Clipboard history is empty — click pastes, Shift+click copies", ar: "الحافظة فارغة", ja: "履歴は空です", pt: "Histórico vazio", zh: "剪贴板历史为空", es: "Historial vacío", de: "Verlauf leer", fr: "Historique vide", tr: "Geçmiş boş", tw: "剪貼簿歷史為空", uk: "Історія буфера порожня", pl: "Historia jest pusta");
        text(dc, empty, RECT { top: list_top, ..area }, FG_DIM, DT_CENTER);
        return;
    }
    let rh = sc(36);
    let gap = sc(6);
    let visible = ((area.bottom - list_top) / (rh + gap)).max(1) as usize;
    for slot in 0..visible {
        let i = scroll + slot;
        let Some(row) = rows.get(i) else { break };
        let y = list_top + slot as i32 * (rh + gap);
        let card = RECT { left: area.left, top: y, right: area.right, bottom: y + rh };
        draw_card(dc, card, CARD_BG, if row.pinned { mix(CARD_LINE, accent, 0.5) } else { CARD_LINE }, sc(14) as f32);
        let ic = match row.kind { 1 => "\u{EB9F}", 2 => "\u{E8B7}", _ => "\u{E8A5}" };
        SelectObject(dc, fonts.glyph);
        text(dc, ic, RECT { left: card.left + sc(8), top: card.top, right: card.left + sc(30), bottom: card.bottom }, if row.pinned { accent } else { FG_DIM }, DT_CENTER);
        SelectObject(dc, fonts.small);
        text(dc, &row.label, RECT { left: card.left + sc(34), top: card.top, right: card.right - sc(38), bottom: card.bottom }, FG_WHITE, DT_LEFT);
        SelectObject(dc, fonts.glyph);
        let pin_r = RECT { left: card.right - sc(32), top: card.top, right: card.right - sc(6), bottom: card.bottom };
        text(dc, if row.pinned { "\u{E840}" } else { "\u{E718}" }, pin_r, if row.pinned { accent } else { FG_DIM }, DT_CENTER);
    }
}

pub(super) fn shelf_hits(area: RECT, count: usize) -> Vec<(RECT, ShelfHit)> {
    let mut out = Vec::new();
    let bot_h = sc(32);
    let drop_r = RECT { left: area.left, top: area.top, right: area.right, bottom: area.top + sc(54) };
    out.push((drop_r, ShelfHit::Dropzone));
    let clr_r = RECT { left: area.right - sc(92), top: area.bottom - bot_h, right: area.right, bottom: area.bottom };
    let drag_r = RECT { left: area.left, top: area.bottom - bot_h, right: clr_r.left - sc(8), bottom: area.bottom };
    out.push((drag_r, ShelfHit::DragAll));
    out.push((clr_r, ShelfHit::Clear));
    let grid_top = drop_r.bottom + sc(10);
    let grid_bot = area.bottom - bot_h - sc(10);
    let cols = 4;
    let cw = (area.right - area.left - sc(24)) / cols as i32;
    let ch = ((grid_bot - grid_top - sc(8)) / 2).max(sc(42));
    for i in 0..count.min(8) {
        let (c, r) = ((i % cols) as i32, (i / cols) as i32);
        let x = area.left + c * (cw + sc(8));
        let y = grid_top + r * (ch + sc(8));
        let card = RECT { left: x, top: y, right: x + cw, bottom: y + ch };
        let rm = RECT { left: card.right - sc(20), top: card.top + sc(2), right: card.right - sc(2), bottom: card.top + sc(20) };
        out.push((rm, ShelfHit::Remove(i)));
        out.push((card, ShelfHit::Card(i)));
    }
    out
}

pub(super) fn shelf_badge_color(path: &str) -> (&'static str, u32) {
    let ext = std::path::Path::new(path).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_uppercase();
    match ext.as_str() {
        "PDF" => ("PDF", WAVE_CRIMSON),
        "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "BMP" => ("PNG", SKY_BLUE),
        "TXT" | "MD" | "LOG" | "RS" | "JSON" | "TOML" => ("TXT", OK_GREEN),
        _ => ("FILE", FG_DIM),
    }
}

pub(super) unsafe fn draw_shelf(dc: HDC, area: RECT, items: &[ShelfItem], fonts: &Fonts, accent: u32) {
    let bot_h = sc(32);
    let drop_r = RECT { left: area.left, top: area.top, right: area.right, bottom: area.top + sc(54) };
    draw_card(dc, drop_r, mix(CARD_BG, accent, 0.08), accent, sc(18) as f32);
    SelectObject(dc, fonts.semi);
    let dz = t!("Перетащите файлы сюда или кликните, чтобы добавить из буфера", "Drop files here or click to add from clipboard", ar: "أسقط الملفات هنا", ja: "ファイルをドロップ", pt: "Solte arquivos aqui", zh: "拖放文件到此处", es: "Suelta archivos aquí", de: "Dateien hier ablegen", fr: "Déposez des fichiers ici", tr: "Dosyaları buraya bırakın", tw: "將檔案拖放至此處", uk: "Перетягніть файли сюди", pl: "Upuść pliki tutaj");
    text(dc, dz, drop_r, FG_WHITE, DT_CENTER);

    let grid_top = drop_r.bottom + sc(10);
    let grid_bot = area.bottom - bot_h - sc(10);
    if items.is_empty() {
        SelectObject(dc, fonts.small);
        let em = t!("Полка пуста — двойной клик по файлу открывает его", "Shelf is empty — double-click a file to open it", ar: "الرف فارغ", ja: "シェルフは空です", pt: "Prateleira vazia", zh: "置物架为空", es: "Estante vacío", de: "Ablage leer", fr: "Étagère vide", tr: "Raf boş", tw: "置物架為空", uk: "Полиця порожня", pl: "Półka jest pusta");
        text(dc, em, RECT { top: grid_top, bottom: grid_bot, ..area }, FG_DIM, DT_CENTER);
    } else {
        let cols = 4;
        let cw = (area.right - area.left - sc(24)) / cols as i32;
        let ch = ((grid_bot - grid_top - sc(8)) / 2).max(sc(42));
        for (i, it) in items.iter().take(8).enumerate() {
            let (c, r) = ((i % cols) as i32, (i / cols) as i32);
            let x = area.left + c * (cw + sc(8));
            let y = grid_top + r * (ch + sc(8));
            let card = RECT { left: x, top: y, right: x + cw, bottom: y + ch };
            let (badge, col) = shelf_badge_color(&it.path);
            draw_card(dc, card, CARD_BG, mix(CARD_LINE, col, 0.35), sc(14) as f32);
            let b_r = RECT { left: card.left + sc(8), top: card.top + sc(8), right: card.left + sc(48), bottom: card.top + sc(26) };
            round_fill(dc, b_r, mix(OLED_BG, col, 0.30), sc(10) as f32);
            SelectObject(dc, fonts.small);
            text(dc, badge, b_r, col, DT_CENTER);
            text(dc, "×", RECT { left: card.right - sc(20), top: card.top + sc(4), right: card.right - sc(4), bottom: card.top + sc(20) }, FG_DIM, DT_CENTER);
            let fname = std::path::Path::new(&it.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| it.path.clone());
            text(dc, &fname, RECT { left: card.left + sc(8), top: card.top + sc(30), right: card.right - sc(8), bottom: card.bottom - sc(6) }, FG_WHITE, DT_LEFT);
        }
    }

    let clr_r = RECT { left: area.right - sc(92), top: area.bottom - bot_h, right: area.right, bottom: area.bottom };
    let drag_r = RECT { left: area.left, top: area.bottom - bot_h, right: clr_r.left - sc(8), bottom: area.bottom };
    round_fill(dc, drag_r, if items.is_empty() { CARD_ALT } else { mix(OLED_BG, accent, 0.35) }, sc(14) as f32);
    SelectObject(dc, fonts.semi);
    let drag_base = t!("Перетащить все", "Drag all", ar: "سحب الكل", ja: "すべてドラッグ", pt: "Arrastar tudo", zh: "拖出全部", es: "Arrastrar todo", de: "Alle ziehen", fr: "Tout glisser", tr: "Tümünü sürükle", tw: "拖出全部", uk: "Перетягнути все", pl: "Przeciągnij");
    text(dc, &format!("{drag_base} [{}]", items.len()), drag_r, if items.is_empty() { FG_DIM } else { FG_WHITE }, DT_CENTER);
    draw_card(dc, clr_r, CARD_ALT, CARD_LINE, sc(14) as f32);
    SelectObject(dc, fonts.small);
    let clr = t!("Очистить", "Clear", ar: "مسح", ja: "消去", pt: "Limpar", zh: "清空", es: "Limpiar", de: "Leeren", fr: "Effacer", tr: "Temizle", tw: "清除", uk: "Очистити", pl: "Wyczyść");
    text(dc, clr, clr_r, FG_DIM, DT_CENTER);
}
