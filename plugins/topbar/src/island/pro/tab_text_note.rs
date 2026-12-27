//! Tabs 4 (`Text` — all 12 `text_tools`) and 5 (`Note` — synced Luna notes, Timer ring, NL Reminders).

use super::super::*;
use super::wave::*;
use winrust_common::luna::{
    island_state::{ReminderItem, TimerHudSnapshot},
    store::NoteItem,
    text_tools,
};

pub(super) const TIMER_PRESETS: [u64; 5] = [5, 10, 15, 25, 45];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextHit {
    Editor,
    Paste,
    Copy,
    Tool(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoteHit {
    NoteTab(usize),
    FmtBullet,
    FmtCheck,
    AddLine,
    DelLine,
    NoteBox,
    TimerPreset(usize),
    TimerToggle,
    TimerReset,
    RemInput,
    RemAdd,
    RemSnooze(usize),
    RemDone(usize),
}

pub(super) fn tool_label(i: usize) -> &'static str {
    match i {
        0 => t!("Раскладка", "Fix layout", ar: "تبديل التخطيط", ja: "配列修正", pt: "Layout", zh: "修正布局", es: "Teclado", de: "Layout", fr: "Clavier", tr: "Düzen", tw: "修正配置", uk: "Розкладка", pl: "Układ"),
        1 => t!("ВЕРХНИЙ", "UPPER", ar: "أحرف كبيرة", ja: "大文字", pt: "MAIÚSC.", zh: "大写", es: "MAYÚS", de: "GROSS", fr: "MAJUSC.", tr: "BÜYÜK", tw: "大寫", uk: "ВЕРХНІЙ", pl: "WIELKIE"),
        2 => t!("нижний", "lower", ar: "أحرف صغيرة", ja: "小文字", pt: "minúsc.", zh: "小写", es: "minús", de: "klein", fr: "minusc.", tr: "küçük", tw: "小寫", uk: "нижній", pl: "małe"),
        3 => t!("Каждое Слово", "Title Case", ar: "بداية كل كلمة", ja: "単語先頭", pt: "Título", zh: "首字母大写", es: "Título", de: "Titel", fr: "Titre", tr: "Başlık", tw: "首字大寫", uk: "Кожне Слово", pl: "Tytuł"),
        4 => t!("Как в предл.", "Sentence", ar: "حالة الجملة", ja: "文頭大文字", pt: "Frase", zh: "句首大写", es: "Frase", de: "Satz", fr: "Phrase", tr: "Cümle", tw: "句首大寫", uk: "Як у реч.", pl: "Zdanie"),
        5 => t!("Транслит", "Translit", ar: "نقحرة", ja: "音訳", pt: "Translit.", zh: "转写", es: "Translit.", de: "Translit.", fr: "Translitt.", tr: "Translit.", tw: "音譯", uk: "Трансліт", pl: "Translit."),
        6 => t!("Склеить", "Join lines", ar: "دمج الأسطر", ja: "行を結合", pt: "Unir linhas", zh: "合并行", es: "Unir líneas", de: "Zeilen", fr: "Joindre", tr: "Birleştir", tw: "合併行", uk: "Зклеїти", pl: "Połącz"),
        7 => t!("Пробелы", "Trim spaces", ar: "إزالة المسافات", ja: "余分な空白", pt: "Espaços", zh: "多余空格", es: "Espacios", de: "Leerzeichen", fr: "Espaces", tr: "Boşluklar", tw: "多餘空白", uk: "Пробіли", pl: "Spacje"),
        8 => t!("JSON формат", "JSON pretty", ar: "تنسيق JSON", ja: "JSON整形", pt: "JSON belo", zh: "JSON 美化", es: "JSON bonito", de: "JSON schön", fr: "JSON joli", tr: "JSON düzen", tw: "JSON 美化", uk: "JSON формат", pl: "JSON format"),
        9 => t!("JSON мини", "JSON min", ar: "ضغط JSON", ja: "JSON圧縮", pt: "JSON min", zh: "JSON 压缩", es: "JSON min", de: "JSON min", fr: "JSON min", tr: "JSON min", tw: "JSON 壓縮", uk: "JSON міні", pl: "JSON min"),
        10 => t!("→ Base64", "→ Base64", ar: "→ Base64", ja: "→ Base64", pt: "→ Base64", zh: "→ Base64", es: "→ Base64", de: "→ Base64", fr: "→ Base64", tr: "→ Base64", tw: "→ Base64", uk: "→ Base64", pl: "→ Base64"),
        _ => t!("Base64 →", "Base64 →", ar: "Base64 →", ja: "Base64 →", pt: "Base64 →", zh: "Base64 →", es: "Base64 →", de: "Base64 →", fr: "Base64 →", tr: "Base64 →", tw: "Base64 →", uk: "Base64 →", pl: "Base64 →"),
    }
}

/// Applies one of the 12 `winrust_common::luna::text_tools` transforms. Returns `(new_text, ok, status_msg)`.
pub(super) fn apply_text_tool(idx: usize, input: &str) -> (String, bool, String) {
    match idx {
        0 => (text_tools::fix_layout(input), true, tool_label(0).to_string()),
        1 => (text_tools::to_upper(input), true, tool_label(1).to_string()),
        2 => (text_tools::to_lower(input), true, tool_label(2).to_string()),
        3 => (text_tools::to_title_case(input), true, tool_label(3).to_string()),
        4 => (text_tools::to_sentence_case(input), true, tool_label(4).to_string()),
        5 => (text_tools::translit(input), true, tool_label(5).to_string()),
        6 => (text_tools::join_lines(input), true, tool_label(6).to_string()),
        7 => (text_tools::drop_extra_spaces(input), true, tool_label(7).to_string()),
        8 => match text_tools::json_pretty(input) {
            Ok(s) => (s, true, "JSON ✓".into()),
            Err(e) => (input.to_string(), false, e),
        },
        9 => match text_tools::json_minify(input) {
            Ok(s) => (s, true, "JSON min ✓".into()),
            Err(e) => (input.to_string(), false, e),
        },
        10 => (text_tools::to_base64(input), true, "Base64 ✓".into()),
        _ => match text_tools::from_base64(input) {
            Ok(s) => (s, true, "Decoded ✓".into()),
            Err(e) => (input.to_string(), false, e),
        },
    }
}

pub(super) fn text_hits(area: RECT) -> Vec<(RECT, TextHit)> {
    let mut out = Vec::with_capacity(15);
    let left_w = (area.right - area.left) * 52 / 100;
    let ed = RECT { left: area.left, top: area.top, right: area.left + left_w, bottom: area.bottom - sc(32) };
    out.push((ed, TextHit::Editor));
    let copy_r = RECT { left: ed.right - sc(78), top: ed.bottom + sc(6), right: ed.right, bottom: area.bottom };
    let paste_r = RECT { left: copy_r.left - sc(84), top: ed.bottom + sc(6), right: copy_r.left - sc(6), bottom: area.bottom };
    out.push((paste_r, TextHit::Paste));
    out.push((copy_r, TextHit::Copy));
    let gx = ed.right + sc(10);
    let cw = (area.right - gx - sc(6)) / 2;
    let ch = (area.bottom - area.top - sc(30)) / 6;
    for i in 0..12 {
        let (c, r) = ((i % 2) as i32, (i / 2) as i32);
        let x = gx + c * (cw + sc(6));
        let y = area.top + r * (ch + sc(6));
        out.push((RECT { left: x, top: y, right: x + cw, bottom: y + ch }, TextHit::Tool(i)));
    }
    out
}

pub(super) unsafe fn draw_text_tab(dc: HDC, area: RECT, text_buf: &str, toast: Option<(&str, bool)>, focused: bool, fonts: &Fonts, accent: u32) {
    let left_w = (area.right - area.left) * 52 / 100;
    let ed = RECT { left: area.left, top: area.top, right: area.left + left_w, bottom: area.bottom - sc(32) };
    draw_card(dc, ed, CARD_BG, if focused { accent } else { CARD_LINE }, sc(16) as f32);
    let stats = text_tools::text_stats(text_buf);
    let body = RECT { left: ed.left + sc(10), top: ed.top + sc(8), right: ed.right - sc(10), bottom: ed.bottom - sc(24) };
    SelectObject(dc, fonts.small);
    let ph = t!("Вставьте или введите текст…", "Paste or type text…", ar: "ألصق أو اكتب النص…", ja: "テキストを入力…", pt: "Cole ou digite…", zh: "粘贴或输入文本…", es: "Pega o escribe…", de: "Text einfügen…", fr: "Collez ou tapez…", tr: "Metin yapıştır…", tw: "貼上或輸入文字…", uk: "Вставте або введіть текст…", pl: "Wklej lub wpisz…");
    let shown = if text_buf.is_empty() { ph } else { text_buf };
    let mut wide: Vec<u16> = shown.encode_utf16().collect();
    SetTextColor(dc, if text_buf.is_empty() { FG_DIM } else { FG_WHITE });
    DrawTextW(dc, wide.as_mut_ptr(), wide.len() as i32, &mut RECT { ..body }, DT_WORDBREAK | DT_NOPREFIX);
    let stat_line = format!("{} ch · {} w · {} ln", stats.chars, stats.words, stats.lines);
    text(dc, &stat_line, RECT { left: ed.left + sc(10), top: ed.bottom - sc(20), right: ed.right - sc(10), bottom: ed.bottom - sc(4) }, FG_DIM, DT_LEFT);

    if let Some((msg, ok)) = toast {
        let banner = RECT { left: area.left, top: ed.bottom + sc(6), right: ed.right - sc(168), bottom: area.bottom };
        round_fill(dc, banner, mix(OLED_BG, if ok { OK_GREEN } else { WAVE_CRIMSON }, 0.25), sc(12) as f32);
        text(dc, msg, RECT { left: banner.left + sc(6), right: banner.right - sc(6), ..banner }, if ok { OK_GREEN } else { WAVE_CRIMSON }, DT_CENTER);
    }
    let copy_r = RECT { left: ed.right - sc(78), top: ed.bottom + sc(6), right: ed.right, bottom: area.bottom };
    let paste_r = RECT { left: copy_r.left - sc(84), top: ed.bottom + sc(6), right: copy_r.left - sc(6), bottom: area.bottom };
    draw_card(dc, paste_r, CARD_ALT, CARD_LINE, sc(12) as f32);
    text(dc, t!("Вставить", "Paste", ar: "لصق", ja: "貼付", pt: "Colar", zh: "粘贴", es: "Pegar", de: "Einfügen", fr: "Coller", tr: "Yapıştır", tw: "貼上", uk: "Вставити", pl: "Wklej"), paste_r, FG_WHITE, DT_CENTER);
    round_fill(dc, copy_r, mix(OLED_BG, accent, 0.32), sc(12) as f32);
    text(dc, t!("Копия", "Copy", ar: "نسخ", ja: "コピー", pt: "Copiar", zh: "复制", es: "Copiar", de: "Kopieren", fr: "Copier", tr: "Kopyala", tw: "複製", uk: "Копія", pl: "Kopiuj"), copy_r, FG_WHITE, DT_CENTER);

    let gx = ed.right + sc(10);
    let cw = (area.right - gx - sc(6)) / 2;
    let ch = (area.bottom - area.top - sc(30)) / 6;
    for i in 0..12 {
        let (c, r) = ((i % 2) as i32, (i / 2) as i32);
        let x = gx + c * (cw + sc(6));
        let y = area.top + r * (ch + sc(6));
        let btn = RECT { left: x, top: y, right: x + cw, bottom: y + ch };
        draw_card(dc, btn, CARD_BG, CARD_LINE, sc(12) as f32);
        text(dc, tool_label(i), btn, FG_WHITE, DT_CENTER);
    }
}

pub(super) fn note_hits(area: RECT, rem_count: usize) -> Vec<(RECT, NoteHit)> {
    let mut out = Vec::new();
    let mid_x = area.left + (area.right - area.left) * 53 / 100;
    let left_r = RECT { left: area.left, top: area.top, right: mid_x - sc(6), bottom: area.bottom };
    let tw = (left_r.right - left_r.left - sc(8)) / 3;
    for i in 0..3 {
        let x = left_r.left + i as i32 * (tw + sc(4));
        out.push((RECT { left: x, top: left_r.top, right: x + tw, bottom: left_r.top + sc(24) }, NoteHit::NoteTab(i)));
    }
    let bar_y = left_r.top + sc(28);
    let bw = sc(30);
    for (i, hit) in [NoteHit::FmtBullet, NoteHit::FmtCheck, NoteHit::AddLine, NoteHit::DelLine].into_iter().enumerate() {
        let x = left_r.left + i as i32 * (bw + sc(4));
        out.push((RECT { left: x, top: bar_y, right: x + bw, bottom: bar_y + sc(22) }, hit));
    }
    out.push((RECT { left: left_r.left, top: bar_y + sc(26), right: left_r.right, bottom: left_r.bottom }, NoteHit::NoteBox));

    let rx = mid_x + sc(6);
    let timer_card = RECT { left: rx, top: area.top, right: area.right, bottom: area.top + sc(122) };
    let pw = (timer_card.right - timer_card.left - sc(32)) / 5;
    for i in 0..5 {
        let x = timer_card.left + sc(8) + i as i32 * (pw + sc(4));
        out.push((RECT { left: x, top: timer_card.bottom - sc(28), right: x + pw, bottom: timer_card.bottom - sc(8) }, NoteHit::TimerPreset(i)));
    }
    out.push((RECT { left: timer_card.right - sc(116), top: timer_card.top + sc(52), right: timer_card.right - sc(54), bottom: timer_card.top + sc(76) }, NoteHit::TimerToggle));
    out.push((RECT { left: timer_card.right - sc(50), top: timer_card.top + sc(52), right: timer_card.right - sc(12), bottom: timer_card.top + sc(76) }, NoteHit::TimerReset));

    let rem_card = RECT { left: rx, top: timer_card.bottom + sc(8), right: area.right, bottom: area.bottom };
    let add_r = RECT { left: rem_card.right - sc(36), top: rem_card.top + sc(8), right: rem_card.right - sc(8), bottom: rem_card.top + sc(32) };
    out.push((add_r, NoteHit::RemAdd));
    out.push((RECT { left: rem_card.left + sc(8), top: rem_card.top + sc(8), right: add_r.left - sc(6), bottom: rem_card.top + sc(32) }, NoteHit::RemInput));
    for i in 0..rem_count.min(3) {
        let y = rem_card.top + sc(38) + i as i32 * sc(26);
        let done_r = RECT { left: rem_card.right - sc(28), top: y, right: rem_card.right - sc(8), bottom: y + sc(22) };
        let snz_r = RECT { left: done_r.left - sc(46), top: y, right: done_r.left - sc(4), bottom: y + sc(22) };
        out.push((snz_r, NoteHit::RemSnooze(i)));
        out.push((done_r, NoteHit::RemDone(i)));
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_note_tab(
    dc: HDC,
    area: RECT,
    note_tab: usize,
    notes: &[NoteItem],
    note_draft: &str,
    focus: u8, // 1 note, 2 reminder
    timer: &TimerHudSnapshot,
    rem_input: &str,
    rems: &[ReminderItem],
    fonts: &Fonts,
    accent: u32,
) {
    let mid_x = area.left + (area.right - area.left) * 53 / 100;
    let left_r = RECT { left: area.left, top: area.top, right: mid_x - sc(6), bottom: area.bottom };
    let tw = (left_r.right - left_r.left - sc(8)) / 3;
    SelectObject(dc, fonts.small);
    let tab_lbls = [
        t!("Заметка 1", "Note 1", ar: "ملاحظة 1", ja: "メモ 1", pt: "Nota 1", zh: "笔记 1", es: "Nota 1", de: "Notiz 1", fr: "Note 1", tr: "Not 1", tw: "筆記 1", uk: "Нотатка 1", pl: "Notatka 1"),
        t!("Заметка 2", "Note 2", ar: "ملاحظة 2", ja: "メモ 2", pt: "Nota 2", zh: "笔记 2", es: "Nota 2", de: "Notiz 2", fr: "Note 2", tr: "Not 2", tw: "筆記 2", uk: "Нотатка 2", pl: "Notatka 2"),
        t!("Список", "Tasks", ar: "المهام", ja: "タスク", pt: "Tarefas", zh: "清单", es: "Tareas", de: "Aufgaben", fr: "Tâches", tr: "Görevler", tw: "清單", uk: "Список", pl: "Zadania"),
    ];
    for i in 0..3 {
        let x = left_r.left + i as i32 * (tw + sc(4));
        let r = RECT { left: x, top: left_r.top, right: x + tw, bottom: left_r.top + sc(24) };
        round_fill(dc, r, if i == note_tab { mix(OLED_BG, accent, 0.30) } else { CARD_ALT }, sc(10) as f32);
        text(dc, tab_lbls[i], r, if i == note_tab { FG_WHITE } else { FG_DIM }, DT_CENTER);
    }
    let bar_y = left_r.top + sc(28);
    let bw = sc(30);
    for (i, g) in ["•", "☐", "+", "⌫"].into_iter().enumerate() {
        let x = left_r.left + i as i32 * (bw + sc(4));
        draw_card(dc, RECT { left: x, top: bar_y, right: x + bw, bottom: bar_y + sc(22) }, CARD_ALT, CARD_LINE, sc(8) as f32);
        text(dc, g, RECT { left: x, top: bar_y, right: x + bw, bottom: bar_y + sc(22) }, FG_WHITE, DT_CENTER);
    }
    let box_r = RECT { left: left_r.left, top: bar_y + sc(26), right: left_r.right, bottom: left_r.bottom };
    draw_card(dc, box_r, CARD_BG, if focus == 1 { accent } else { CARD_LINE }, sc(14) as f32);
    let mut y = box_r.top + sc(8);
    for it in notes.iter().take(6) {
        let pref = if it.done { "☑ " } else { "☐ " };
        text(dc, &format!("{pref}{}", it.text), RECT { left: box_r.left + sc(10), top: y, right: box_r.right - sc(10), bottom: y + sc(22) }, if it.done { FG_DIM } else { FG_WHITE }, DT_LEFT);
        y += sc(22);
    }
    let draft_line = if note_draft.is_empty() { t!("+ Новая строка…", "+ New line…", ar: "+ سطر جديد…", ja: "+ 新しい行…", pt: "+ Nova linha…", zh: "+ 新行…", es: "+ Nueva línea…", de: "+ Neue Zeile…", fr: "+ Nouvelle ligne…", tr: "+ Yeni satır…", tw: "+ 新增一行…", uk: "+ Новий рядок…", pl: "+ Nowa linia…") } else { note_draft };
    text(dc, draft_line, RECT { left: box_r.left + sc(10), top: box_r.bottom - sc(26), right: box_r.right - sc(10), bottom: box_r.bottom - sc(6) }, if note_draft.is_empty() { FG_DIM } else { accent }, DT_LEFT);

    // Right top: Amber Timer Ring
    let rx = mid_x + sc(6);
    let tc = RECT { left: rx, top: area.top, right: area.right, bottom: area.top + sc(122) };
    draw_card(dc, tc, CARD_BG, CARD_LINE, sc(16) as f32);
    let frac = if timer.total_secs > 0 { timer.remain_secs as f32 / timer.total_secs as f32 } else { 0.0 };
    let ring_cx = (tc.left + sc(48)) as f32;
    let ring_cy = (tc.top + sc(48)) as f32;
    draw_arc_ring(dc, ring_cx, ring_cy, sc(32) as f32, sc(5) as f32, frac, CARD_LINE, WAVE_AMBER);
    SelectObject(dc, fonts.semi);
    text(dc, &format!("{}:{:02}", timer.remain_secs / 60, timer.remain_secs % 60), RECT { left: tc.left + sc(12), top: tc.top + sc(34), right: tc.left + sc(84), bottom: tc.top + sc(62) }, WAVE_AMBER, DT_CENTER);
    let tgl_r = RECT { left: tc.right - sc(116), top: tc.top + sc(52), right: tc.right - sc(54), bottom: tc.top + sc(76) };
    let rst_r = RECT { left: tc.right - sc(50), top: tc.top + sc(52), right: tc.right - sc(12), bottom: tc.top + sc(76) };
    round_fill(dc, tgl_r, mix(OLED_BG, WAVE_AMBER, 0.35), sc(10) as f32);
    SelectObject(dc, fonts.small);
    text(dc, if timer.running { t!("Пауза", "Pause", ar: "إيقاف", ja: "停止", pt: "Pausa", zh: "暂停", es: "Pausa", de: "Pause", fr: "Pause", tr: "Duraklat", tw: "暫停", uk: "Пауза", pl: "Pauza") } else { t!("Старт", "Start", ar: "بدء", ja: "開始", pt: "Iniciar", zh: "开始", es: "Iniciar", de: "Start", fr: "Lancer", tr: "Başlat", tw: "開始", uk: "Старт", pl: "Start") }, tgl_r, WAVE_AMBER, DT_CENTER);
    draw_card(dc, rst_r, CARD_ALT, CARD_LINE, sc(10) as f32);
    text(dc, "↺", rst_r, FG_DIM, DT_CENTER);
    let pw = (tc.right - tc.left - sc(32)) / 5;
    for (i, &mins) in TIMER_PRESETS.iter().enumerate() {
        let x = tc.left + sc(8) + i as i32 * (pw + sc(4));
        let pr = RECT { left: x, top: tc.bottom - sc(28), right: x + pw, bottom: tc.bottom - sc(8) };
        draw_card(dc, pr, CARD_ALT, CARD_LINE, sc(8) as f32);
        text(dc, &format!("{mins}m"), pr, FG_WHITE, DT_CENTER);
    }

    // Right bottom: Natural-language Reminders
    let rc = RECT { left: rx, top: tc.bottom + sc(8), right: area.right, bottom: area.bottom };
    draw_card(dc, rc, CARD_BG, CARD_LINE, sc(16) as f32);
    let add_r = RECT { left: rc.right - sc(36), top: rc.top + sc(8), right: rc.right - sc(8), bottom: rc.top + sc(32) };
    let inp_r = RECT { left: rc.left + sc(8), top: rc.top + sc(8), right: add_r.left - sc(6), bottom: rc.top + sc(32) };
    draw_card(dc, inp_r, CARD_ALT, if focus == 2 { WAVE_AMBER } else { CARD_LINE }, sc(10) as f32);
    let rem_ph = t!("через 10 мин чай…", "in 10 min tea…", ar: "خلال 10 د شاي…", ja: "10分後にお茶…", pt: "em 10 min chá…", zh: "10分钟后喝茶…", es: "en 10 min té…", de: "in 10 Min Tee…", fr: "dans 10 min thé…", tr: "10 dk çay…", tw: "10 分鐘後喝茶…", uk: "через 10 хв чай…", pl: "za 10 min herbata…");
    text(dc, if rem_input.is_empty() { rem_ph } else { rem_input }, RECT { left: inp_r.left + sc(8), right: inp_r.right - sc(6), ..inp_r }, if rem_input.is_empty() { FG_DIM } else { FG_WHITE }, DT_LEFT);
    round_fill(dc, add_r, mix(OLED_BG, WAVE_AMBER, 0.35), sc(10) as f32);
    text(dc, "+", add_r, WAVE_AMBER, DT_CENTER);
    for (i, r) in rems.iter().filter(|x| !x.done).take(3).enumerate() {
        let ry = rc.top + sc(38) + i as i32 * sc(26);
        let done_r = RECT { left: rc.right - sc(28), top: ry, right: rc.right - sc(8), bottom: ry + sc(22) };
        let snz_r = RECT { left: done_r.left - sc(46), top: ry, right: done_r.left - sc(4), bottom: ry + sc(22) };
        text(dc, &r.text, RECT { left: rc.left + sc(10), top: ry, right: snz_r.left - sc(4), bottom: ry + sc(22) }, FG_WHITE, DT_LEFT);
        round_fill(dc, snz_r, CARD_ALT, sc(8) as f32);
        text(dc, "+10m", snz_r, WAVE_AMBER, DT_CENTER);
        round_fill(dc, done_r, mix(OLED_BG, OK_GREEN, 0.25), sc(8) as f32);
        text(dc, "✓", done_r, OK_GREEN, DT_CENTER);
    }
}
