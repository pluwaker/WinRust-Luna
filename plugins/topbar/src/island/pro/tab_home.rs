//! Tab 1 (`Home`): OLED media player with radial glow, volume/output mixer, shortcut dock, and 2×4 quick-action tiles.

use super::super::*;
use super::wave::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HomeHit {
    Seek,
    Prev,
    Play,
    Next,
    Lyrics,
    Mute,
    VolSlider,
    Output,
    Dock(usize),
    Action(usize),
}

pub(super) const ACTION_ICONS: [&str; 8] = [
    "\u{E7A8}", // Область
    "\u{E740}", // Весь экран
    "\u{E8D2}", // Текст с экрана (OCR)
    "\u{ED14}", // QR-код
    "\u{EF3C}", // Пипетка
    "\u{E8A4}", // Без формата
    "\u{E714}", // Запись экрана
    "\u{E756}", // Команда
];

pub(super) fn action_label(i: usize) -> &'static str {
    match i {
        0 => t!("Область", "Region", ar: "منطقة", ja: "範囲", pt: "Região", zh: "区域", es: "Región", de: "Bereich", fr: "Zone", tr: "Bölge", tw: "區域", uk: "Регіон", pl: "Obszar"),
        1 => t!("Весь экран", "Full screen", ar: "الشاشة كاملة", ja: "全画面", pt: "Tela cheia", zh: "全屏", es: "Pantalla", de: "Vollbild", fr: "Plein écran", tr: "Tam ekran", tw: "全螢幕", uk: "Весь екран", pl: "Pełny ekran"),
        2 => t!("Текст с экрана", "Screen OCR", ar: "نسخ النص", ja: "文字認識", pt: "OCR tela", zh: "识字", es: "OCR", de: "Text OCR", fr: "OCR écran", tr: "OCR", tw: "螢幕文字", uk: "Текст OCR", pl: "OCR ekranu"),
        3 => t!("QR-код", "QR code", ar: "رمز QR", ja: "QRコード", pt: "Código QR", zh: "二维码", es: "Código QR", de: "QR-Code", fr: "Code QR", tr: "QR kod", tw: "QR 碼", uk: "QR-код", pl: "Kod QR"),
        4 => t!("Пипетка", "Eyedropper", ar: "قطّارة", ja: "スポイト", pt: "Conta-gotas", zh: "取色", es: "Cuentagotas", de: "Pipette", fr: "Pipette", tr: "Damlalık", tw: "滴管", uk: "Піпетка", pl: "Pipeta"),
        5 => t!("Без формата", "Plain paste", ar: "لصق نص فقط", ja: "書式なし貼付", pt: "Colar puro", zh: "纯文本", es: "Sin formato", de: "Unformatiert", fr: "Sans format", tr: "Düz yapıştır", tw: "純文字貼上", uk: "Без формату", pl: "Bez formatu"),
        6 => t!("Запись экрана", "Screen rec", ar: "تسجيل الشاشة", ja: "画面録画", pt: "Gravar tela", zh: "录屏", es: "Grabar", de: "Aufnahme", fr: "Enregistrer", tr: "Kayıt", tw: "螢幕錄影", uk: "Запис екрана", pl: "Nagrywanie"),
        _ => t!("Команда", "Command", ar: "أمر", ja: "コマンド", pt: "Comando", zh: "命令", es: "Comando", de: "Befehl", fr: "Commande", tr: "Komut", tw: "指令", uk: "Команда", pl: "Polecenie"),
    }
}

pub(super) const DOCK_ICONS: [&str; 4] = ["\u{E8B7}", "\u{E756}", "\u{E774}", "\u{E713}"];

pub(super) fn hits(area: RECT) -> Vec<(RECT, HomeHit)> {
    let mut out = Vec::with_capacity(20);
    let mid_x = area.left + (area.right - area.left) * 56 / 100;
    let bot = area.bottom - sc(4);
    let player = RECT { left: area.left, top: area.top, right: mid_x - sc(8), bottom: area.top + sc(146) };
    let mixer = RECT { left: player.left, top: player.bottom + sc(8), right: player.right, bottom: player.bottom + sc(48) };
    let dock = RECT { left: player.left, top: mixer.bottom + sc(8), right: player.right, bottom: bot };

    // Player controls
    out.push((RECT { left: player.left + sc(14), top: player.top + sc(84), right: player.right - sc(14), bottom: player.top + sc(102) }, HomeHit::Seek));
    let cy = player.top + sc(122);
    let px = (player.left + player.right) / 2;
    let sq = |cx: i32, sz: i32| RECT { left: cx - sz / 2, top: cy - sz / 2, right: cx + sz / 2, bottom: cy + sz / 2 };
    out.push((sq(px - sc(46), sc(28)), HomeHit::Prev));
    out.push((sq(px, sc(34)), HomeHit::Play));
    out.push((sq(px + sc(46), sc(28)), HomeHit::Next));
    out.push((sq(player.right - sc(26), sc(28)), HomeHit::Lyrics));

    // Mixer row
    let my = (mixer.top + mixer.bottom) / 2;
    out.push((RECT { left: mixer.left + sc(8), top: my - sc(13), right: mixer.left + sc(34), bottom: my + sc(13) }, HomeHit::Mute));
    out.push((RECT { left: mixer.left + sc(40), top: my - sc(10), right: mixer.right - sc(108), bottom: my + sc(10) }, HomeHit::VolSlider));
    out.push((RECT { left: mixer.right - sc(102), top: my - sc(13), right: mixer.right - sc(8), bottom: my + sc(13) }, HomeHit::Output));

    // Shortcut dock (4 tiles)
    let dw = (dock.right - dock.left - sc(18)) / 4;
    for i in 0..4 {
        let x0 = dock.left + i as i32 * (dw + sc(6));
        out.push((RECT { left: x0, top: dock.top, right: x0 + dw, bottom: dock.bottom }, HomeHit::Dock(i)));
    }

    // Right column: 2×4 quick-action tiles
    let gx0 = mid_x + sc(6);
    let gw = (area.right - gx0 - sc(8)) / 2;
    let gh = (bot - area.top - sc(24)) / 4;
    for i in 0..8 {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let x = gx0 + col * (gw + sc(8));
        let y = area.top + row * (gh + sc(8));
        out.push((RECT { left: x, top: y, right: x + gw, bottom: y + gh }, HomeHit::Action(i)));
    }
    out
}

fn contrast_on(c: u32) -> u32 {
    let luma = (c & 0xFF) * 299 + ((c >> 8) & 0xFF) * 587 + ((c >> 16) & 0xFF) * 114;
    if luma < 140_000 { FG_WHITE } else { OLED_BG }
}

pub(super) unsafe fn draw(
    dc: HDC,
    area: RECT,
    m: Option<&crate::quick::Media>,
    phase: f32,
    vol_pct: i32,
    muted: bool,
    output_name: &str,
    fonts: &Fonts,
    accent: u32,
    lyric_line: Option<&str>,
) {
    let mid_x = area.left + (area.right - area.left) * 56 / 100;
    let bot = area.bottom - sc(4);
    let player = RECT { left: area.left, top: area.top, right: mid_x - sc(8), bottom: area.top + sc(146) };
    let mixer = RECT { left: player.left, top: player.bottom + sc(8), right: player.right, bottom: player.bottom + sc(48) };
    let dock = RECT { left: player.left, top: mixer.bottom + sc(8), right: player.right, bottom: bot };

    // 1. OLED Media Player with radial ambient glow
    draw_card(dc, player, CARD_BG, CARD_LINE, sc(22) as f32);
    let glow_c = if m.is_some_and(|x| x.playing) { super::shape::resolve_music_wave_color(accent, m) } else { accent };
    draw_radial_glow(dc, (player.left + sc(48)) as f32, (player.top + sc(48)) as f32, sc(82) as f32, glow_c, 165);
    let art = RECT { left: player.left + sc(14), top: player.top + sc(14), right: player.left + sc(70), bottom: player.top + sc(70) };
    let (tk, cf) = m.map_or(("", ""), |md| (md.track_key.as_str(), md.cover_file.as_str()));
    luna_view::draw_cover_or_badge(dc, art, tk, cf, sc(16) as f32, OLED_BG, glow_c, fonts.art);

    let (title, artist, playing, pos, len) = match m {
        Some(md) => (
            if md.title.is_empty() { "Untitled" } else { md.title.as_str() },
            if let Some(l) = lyric_line.filter(|s| !s.is_empty()) { l } else { md.artist.as_str() },
            md.playing,
            pos_now(md),
            md.len,
        ),
        None => (
            t!("Нет воспроизведения", "Nothing playing", ar: "لا يوجد تشغيل", ja: "再生なし", pt: "Nada tocando", zh: "未在播放", es: "Sin reproducción", de: "Keine Wiedergabe", fr: "Aucune lecture", tr: "Oynatılan yok", tw: "目前未播放", uk: "Нічого не грає", pl: "Brak odtwarzania"),
            t!("Запустите музыку или видео", "Start music or video", ar: "شغّل موسيقى أو فيديو", ja: "音楽や動画を再生", pt: "Inicie música ou vídeo", zh: "播放音乐或视频", es: "Reproduce música o vídeo", de: "Musik oder Video starten", fr: "Lancez musique ou vidéo", tr: "Müzik veya video başlat", tw: "開始播放音樂或影片", uk: "Запустіть музику або відео", pl: "Włącz muzykę lub wideo"),
            false,
            0,
            0,
        ),
    };
    SelectObject(dc, fonts.title);
    text(dc, title, RECT { left: art.right + sc(12), top: player.top + sc(16), right: player.right - sc(44), bottom: player.top + sc(38) }, FG_WHITE, DT_LEFT);
    SelectObject(dc, fonts.small);
    text(dc, artist, RECT { left: art.right + sc(12), top: player.top + sc(40), right: player.right - sc(44), bottom: player.top + sc(60) }, if lyric_line.is_some() { glow_c } else { FG_DIM }, DT_LEFT);
    if playing {
        super::viz::draw_equalizer(dc, player.right - sc(36), player.top + sc(38), phase, accent);
    }

    // Seek bar
    let frac = if len > 0 { pos as f32 / len as f32 } else { 0.0 };
    let bar = RECT { left: player.left + sc(14), top: player.top + sc(89), right: player.right - sc(14), bottom: player.top + sc(94) };
    draw_progress(dc, bar, frac, CARD_LINE, if playing { accent } else { FG_WHITE });
    SelectObject(dc, fonts.small);
    text(dc, &mmss(pos), RECT { left: bar.left, top: bar.bottom + sc(2), right: bar.left + sc(44), bottom: bar.bottom + sc(16) }, FG_DIM, DT_LEFT);
    if len > 0 {
        text(dc, &format!("-{}", mmss((len - pos).max(0))), RECT { left: bar.right - sc(48), top: bar.bottom + sc(2), right: bar.right, bottom: bar.bottom + sc(16) }, FG_DIM, DT_RIGHT);
    }

    // Transport buttons + lyrics toggle
    let cy = player.top + sc(120);
    let px = (player.left + player.right) / 2;
    let sq = |cx: i32, sz: i32| RECT { left: cx - sz / 2, top: cy - sz / 2, right: cx + sz / 2, bottom: cy + sz / 2 };
    SelectObject(dc, fonts.glyph);
    text(dc, "\u{E892}", sq(px - sc(46), sc(28)), FG_WHITE, DT_CENTER);
    round_fill(dc, sq(px, sc(34)), if playing { accent } else { FG_WHITE }, sc(34) as f32);
    text(dc, if playing { "\u{E769}" } else { "\u{E768}" }, sq(px, sc(34)), if playing { contrast_on(accent) } else { OLED_BG }, DT_CENTER);
    text(dc, "\u{E893}", sq(px + sc(46), sc(28)), FG_WHITE, DT_CENTER);
    let lyr_r = sq(player.right - sc(26), sc(28));
    let lyr_on = luna_lyrics::is_open();
    if lyr_on { round_fill(dc, lyr_r, mix(OLED_BG, accent, 0.30), sc(16) as f32); }
    text(dc, "\u{E8FD}", lyr_r, if lyr_on { accent } else { FG_DIM }, DT_CENTER);

    // 2. Volume / Output mixer strip
    draw_card(dc, mixer, CARD_BG, CARD_LINE, sc(18) as f32);
    let my = (mixer.top + mixer.bottom) / 2;
    SelectObject(dc, fonts.glyph);
    text(dc, if muted { G_MUTE } else { "\u{E767}" }, RECT { left: mixer.left + sc(8), top: my - sc(13), right: mixer.left + sc(34), bottom: my + sc(13) }, if muted { WAVE_CRIMSON } else { FG_WHITE }, DT_CENTER);
    let vr = RECT { left: mixer.left + sc(40), top: my - sc(3), right: mixer.right - sc(108), bottom: my + sc(3) };
    draw_progress(dc, vr, if muted { 0.0 } else { vol_pct.clamp(0, 100) as f32 / 100.0 }, CARD_LINE, accent);
    let out_r = RECT { left: mixer.right - sc(102), top: my - sc(12), right: mixer.right - sc(8), bottom: my + sc(12) };
    round_fill(dc, out_r, CARD_ALT, sc(12) as f32);
    SelectObject(dc, fonts.small);
    let out_lbl = if output_name.is_empty() { "Output" } else { output_name };
    text(dc, out_lbl, RECT { left: out_r.left + sc(6), right: out_r.right - sc(6), ..out_r }, FG_WHITE, DT_CENTER);

    // 3. Shortcut dock
    let dw = (dock.right - dock.left - sc(18)) / 4;
    let labels = [
        t!("Файлы", "Files", ar: "ملفات", ja: "ファイル", pt: "Arquivos", zh: "文件", es: "Archivos", de: "Dateien", fr: "Fichiers", tr: "Dosyalar", tw: "檔案", uk: "Файли", pl: "Pliki"),
        t!("Терминал", "Terminal", ar: "الطرفية", ja: "端末", pt: "Terminal", zh: "终端", es: "Terminal", de: "Terminal", fr: "Terminal", tr: "Terminal", tw: "終端機", uk: "Термінал", pl: "Terminal"),
        t!("Браузер", "Browser", ar: "المتصفح", ja: "ブラウザ", pt: "Navegador", zh: "浏览器", es: "Navegador", de: "Browser", fr: "Navigateur", tr: "Tarayıcı", tw: "瀏覽器", uk: "Браузер", pl: "Przegląd."),
        t!("Настройки", "Settings", ar: "الإعدادات", ja: "設定", pt: "Ajustes", zh: "设置", es: "Ajustes", de: "Einstell.", fr: "Réglages", tr: "Ayarlar", tw: "設定", uk: "Параметри", pl: "Ustaw."),
    ];
    for i in 0..4 {
        let x0 = dock.left + i as i32 * (dw + sc(6));
        let r = RECT { left: x0, top: dock.top, right: x0 + dw, bottom: dock.bottom };
        draw_card(dc, r, CARD_BG, CARD_LINE, sc(16) as f32);
        SelectObject(dc, fonts.glyph);
        text(dc, DOCK_ICONS[i], RECT { left: r.left, top: r.top + sc(4), right: r.right, bottom: r.bottom - sc(14) }, accent, DT_CENTER);
        SelectObject(dc, fonts.small);
        text(dc, labels[i], RECT { left: r.left + sc(2), top: r.bottom - sc(18), right: r.right - sc(2), bottom: r.bottom - sc(2) }, FG_DIM, DT_CENTER);
    }

    // 4. Right column: 2×4 quick-action tiles
    let gx0 = mid_x + sc(6);
    let gw = (area.right - gx0 - sc(8)) / 2;
    let gh = (bot - area.top - sc(24)) / 4;
    for i in 0..8 {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let x = gx0 + col * (gw + sc(8));
        let y = area.top + row * (gh + sc(8));
        let r = RECT { left: x, top: y, right: x + gw, bottom: y + gh };
        draw_card(dc, r, CARD_BG, CARD_LINE, sc(18) as f32);
        let ic = RECT { left: r.left + sc(10), top: r.top, right: r.left + sc(32), bottom: r.bottom };
        SelectObject(dc, fonts.glyph);
        let ic_c = match i { 6 => WAVE_CRIMSON, 4 => WAVE_AMBER, 5 => OK_GREEN, _ => accent };
        text(dc, ACTION_ICONS[i], ic, ic_c, DT_CENTER);
        SelectObject(dc, fonts.small);
        text(dc, action_label(i), RECT { left: r.left + sc(34), top: r.top, right: r.right - sc(8), bottom: r.bottom }, FG_WHITE, DT_LEFT);
    }
}
