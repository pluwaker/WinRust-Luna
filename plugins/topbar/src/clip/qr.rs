//! Pure-Rust QR code decoder for screen-captured BGRA regions (zero external crates).

use std::sync::Mutex;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

enum Done { Copied(String), Empty, Failed }
static DONE: Mutex<Option<Done>> = Mutex::new(None);

/// Starts QR decoding on a worker thread, copies decoded text to clipboard, and notifies the bar (`SNIP`, 18).
pub(crate) fn start(bar: HWND, w: i32, h: i32, bgra: Vec<u8>) {
    let bar_raw = bar as isize;
    crate::shared::spawn(move || {
        let bar = bar_raw as HWND;
        let done = match decode_bgra(w, h, &bgra) {
            Some(text) if unsafe { crate::hist::set_text(bar, &text) } => Done::Copied(text),
            Some(_) => Done::Failed,
            None => Done::Empty,
        };
        if let Ok(mut d) = DONE.lock() { *d = Some(done); }
        unsafe { PostMessageW(bar, crate::SNIP, 18, 0) };
    });
}

/// Shows the QR scan result toast above the taskbar.
pub(crate) unsafe fn qr_notice(bar: HWND) {
    let Some(done) = DONE.lock().ok().and_then(|mut d| d.take()) else { return };
    let msg = match done {
        Done::Copied(s) => {
            let short: String = s.chars().take(60).collect();
            tf!("QR скопирован: {short}", "QR copied: {short}", ar: "تم نسخ QR: {short}", ja: "QR コピー完了: {short}", pt: "QR copiado: {short}", zh: "已复制二维码：{short}", es: "QR copiado: {short}", de: "QR kopiert: {short}", fr: "QR copié : {short}", tr: "QR kopyalandı: {short}", tw: "已複製 QR：{short}", uk: "QR скопійовано: {short}", pl: "Skopiowano QR: {short}")
        }
        Done::Empty => t!("QR-код не найден", "No QR code found", ar: "لم يُعثر على رمز QR", ja: "QR コードが見つかりません", pt: "Nenhum código QR encontrado", zh: "未找到二维码", es: "No se encontró código QR", de: "Kein QR-Code gefunden", fr: "Aucun code QR trouvé", tr: "QR kod bulunamadı", tw: "找不到 QR 碼", uk: "QR-код не знайдено", pl: "Nie znaleziono kodu QR").to_string(),
        Done::Failed => t!("Не удалось скопировать QR", "Could not copy QR", ar: "تعذّر نسخ QR", ja: "QR をコピーできませんでした", pt: "Não foi possível copiar QR", zh: "无法复制二维码", es: "No se pudo copiar QR", de: "QR konnte nicht kopiert werden", fr: "Impossible de copier QR", tr: "QR kopyalanamadı", tw: "無法複製 QR", uk: "Не вдалося скопійовати QR", pl: "Nie udało się skopiować QR").to_string(),
    };
    crate::shot::forget_notice();
    crate::shot::say(bar, msg);
}

fn otsu_threshold(gray: &[u8]) -> u8 {
    let mut hist = [0u32; 256];
    for &v in gray { hist[v as usize] += 1; }
    let total = gray.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best_var, mut best_t) = (0.0, 0.0, -1.0, 128u8);
    for (t, &c) in hist.iter().enumerate() {
        w_b += c as f64;
        if w_b == 0.0 { continue; }
        let w_f = total - w_b;
        if w_f == 0.0 { break; }
        sum_b += t as f64 * c as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let var = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if var > best_var { best_var = var; best_t = t as u8; }
    }
    best_t
}

fn match_11311(r: [i32; 5]) -> bool {
    let total: i32 = r.iter().sum();
    if total < 7 { return false; }
    let unit = total as f32 / 7.0;
    let ok = |v: i32, mult: f32| { let e = mult * unit; (v as f32) >= e * 0.4 && (v as f32) <= e * 1.9 + 1.0 };
    ok(r[0], 1.0) && ok(r[1], 1.0) && ok(r[2], 3.0) && ok(r[3], 1.0) && ok(r[4], 1.0)
}

fn vertical_check(bin: &[u8], w: usize, h: usize, cx: usize, cy: usize) -> Option<(f32, f32)> {
    let mut y0 = cy; while y0 > 0 && bin[y0 * w + cx] == 1 { y0 -= 1; }
    if bin[y0 * w + cx] == 0 { y0 += 1; }
    let mut y1 = cy; while y1 + 1 < h && bin[(y1 + 1) * w + cx] == 1 { y1 += 1; }
    let mut u0 = y0; if u0 == 0 { return None; } u0 -= 1;
    let mut c_lw = 0; while bin[u0 * w + cx] == 0 { c_lw += 1; if u0 == 0 { return None; } u0 -= 1; }
    let mut c_d0 = 0; while bin[u0 * w + cx] == 1 { c_d0 += 1; if u0 == 0 { break; } u0 -= 1; }
    let mut d0 = y1 + 1; if d0 >= h { return None; }
    let mut c_rw = 0; while d0 < h && bin[d0 * w + cx] == 0 { c_rw += 1; d0 += 1; }
    let mut c_d1 = 0; while d0 < h && bin[d0 * w + cx] == 1 { c_d1 += 1; d0 += 1; }
    let runs = [c_d0, c_lw, (y1 - y0 + 1) as i32, c_rw, c_d1];
    if !match_11311(runs) { return None; }
    Some(((y0 + y1) as f32 * 0.5, runs.iter().sum::<i32>() as f32 / 7.0))
}

fn find_finders(bin: &[u8], w: usize, h: usize) -> Vec<(f32, f32, f32)> {
    let mut cands: Vec<(f32, f32, f32, usize)> = Vec::new();
    for y in (0..h).step_by(if h > 600 { 2 } else { 1 }) {
        let mut r = [0i32; 5];
        let mut idx = 0usize;
        let row = &bin[y * w..(y + 1) * w];
        for (x, &p) in row.iter().enumerate() {
            if idx == 0 && r[0] == 0 && p == 0 { continue; }
            let want_dark = idx % 2 == 0;
            if (p == 1) == want_dark {
                r[idx] += 1;
            } else if idx < 4 {
                idx += 1; r[idx] = 1;
            } else {
                if match_11311(r) {
                    let cx = (x as i32 - r[4] - r[3] - r[2] / 2).clamp(0, w as i32 - 1) as usize;
                    if let Some((cy, mod_sz)) = vertical_check(bin, w, h, cx, y) {
                        let merged = cands.iter_mut().find(|c| (c.0 - cx as f32).abs() < mod_sz * 2.5 && (c.1 - cy).abs() < mod_sz * 2.5);
                        if let Some(m) = merged {
                            let n = m.3 as f32;
                            m.0 = (m.0 * n + cx as f32) / (n + 1.0);
                            m.1 = (m.1 * n + cy) / (n + 1.0);
                            m.2 = (m.2 * n + mod_sz) / (n + 1.0);
                            m.3 += 1;
                        } else {
                            cands.push((cx as f32, cy, mod_sz, 1));
                        }
                    }
                }
                r = [r[2], r[3], r[4], 1, 0];
                idx = 3;
            }
        }
    }
    cands.sort_by(|a, b| b.3.cmp(&a.3));
    cands.into_iter().take(3).map(|c| (c.0, c.1, c.2)).collect()
}

fn order_finders(pts: &[(f32, f32, f32)]) -> Option<((f32, f32), (f32, f32), (f32, f32), f32)> {
    if pts.len() < 3 { return None; }
    let dist2 = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
    let p = [(pts[0].0, pts[0].1), (pts[1].0, pts[1].1), (pts[2].0, pts[2].1)];
    let (d01, d12, d02) = (dist2(p[0], p[1]), dist2(p[1], p[2]), dist2(p[0], p[2]));
    let (tl, mut a, mut b) = if d12 >= d01 && d12 >= d02 { (p[0], p[1], p[2]) }
        else if d02 >= d01 { (p[1], p[0], p[2]) } else { (p[2], p[0], p[1]) };
    let cross = (a.0 - tl.0) * (b.1 - tl.1) - (a.1 - tl.1) * (b.0 - tl.0);
    if cross < 0.0 { std::mem::swap(&mut a, &mut b); }
    let mod_sz = (pts[0].2 + pts[1].2 + pts[2].2) / 3.0;
    Some((tl, a, b, mod_sz))
}

const VALID_FORMAT: [u16; 32] = [
    0x5412, 0x5125, 0x5E7C, 0x5B4B, 0x45F9, 0x40CE, 0x4F97, 0x4AA0,
    0x77C4, 0x72F3, 0x7DAA, 0x789D, 0x662F, 0x6318, 0x6C41, 0x6976,
    0x1689, 0x13BE, 0x1CE7, 0x19D0, 0x0762, 0x0255, 0x0D0C, 0x083B,
    0x355F, 0x3068, 0x3F31, 0x3A06, 0x24B4, 0x2183, 0x2EDA, 0x2BED,
];

fn decode_format(bits: u16) -> Option<u8> {
    let best = VALID_FORMAT.iter().enumerate()
        .map(|(i, &code)| (i, (bits ^ code).count_ones()))
        .min_by_key(|&(_, d)| d)?;
    (best.1 <= 3).then_some((best.0 & 7) as u8)
}

fn mask_bit(mask: u8, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c) % 2 == 0,
        1 => r % 2 == 0,
        2 => c % 3 == 0,
        3 => (r + c) % 3 == 0,
        4 => (r / 2 + c / 3) % 2 == 0,
        5 => ((r * c) % 2 + (r * c) % 3) == 0,
        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
        _ => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
    }
}

fn is_function(n: usize, ver: usize, r: usize, c: usize) -> bool {
    let in_tl = r < 9 && c < 9;
    let in_tr = r < 9 && c >= n - 8;
    let in_bl = r >= n - 8 && c < 9;
    if in_tl || in_tr || in_bl || r == 6 || c == 6 { return true; }
    if ver >= 7 && ((r < 6 && c >= n - 11 && c < n - 8) || (c < 6 && r >= n - 11 && r < n - 8)) { return true; }
    const ALIGN: [&[usize]; 11] = [
        &[], &[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34],
        &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50],
    ];
    let centers = ALIGN.get(ver).copied().unwrap_or(&[]);
    for &ar in centers {
        for &ac in centers {
            let skip = (ar < 9 && ac < 9) || (ar < 9 && ac >= n - 9) || (ar >= n - 9 && ac < 9);
            if !skip && r.abs_diff(ar) <= 2 && c.abs_diff(ac) <= 2 { return true; }
        }
    }
    false
}

fn extract_bits(grid: &[u8], n: usize, ver: usize, mask: u8) -> Vec<u8> {
    let mut bits = Vec::with_capacity(n * n);
    let mut col = n as i32 - 1;
    let mut upward = true;
    while col > 0 {
        if col == 6 { col -= 1; }
        for step in 0..n {
            let r = if upward { n - 1 - step } else { step };
            for off in 0..2 {
                let c = (col - off) as usize;
                if !is_function(n, ver, r, c) {
                    let b = grid[r * n + c] ^ (mask_bit(mask, r, c) as u8);
                    bits.push(b);
                }
            }
        }
        upward = !upward;
        col -= 2;
    }
    bits
}

fn read_bits(bits: &[u8], pos: &mut usize, count: usize) -> Option<u32> {
    if *pos + count > bits.len() { return None; }
    let mut v = 0u32;
    for _ in 0..count { v = (v << 1) | bits[*pos] as u32; *pos += 1; }
    Some(v)
}

fn decode_bitstream(bits: &[u8], ver: usize) -> Option<String> {
    let mut pos = 0usize;
    let mut bytes = Vec::new();
    const ALPHA: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    while pos + 4 <= bits.len() {
        let mode = read_bits(bits, &mut pos, 4)?;
        match mode {
            0 => break,
            7 => {
                let b1 = read_bits(bits, &mut pos, 8)?;
                if b1 & 0x80 != 0 { let _ = read_bits(bits, &mut pos, 8)?; }
                if b1 & 0xC0 == 0xC0 { let _ = read_bits(bits, &mut pos, 8)?; }
            }
            1 => {
                let cc = if ver <= 9 { 10 } else { 12 };
                let mut rem = read_bits(bits, &mut pos, cc)? as usize;
                while rem >= 3 { bytes.extend_from_slice(format!("{:03}", read_bits(bits, &mut pos, 10)?).as_bytes()); rem -= 3; }
                if rem == 2 { bytes.extend_from_slice(format!("{:02}", read_bits(bits, &mut pos, 7)?).as_bytes()); }
                else if rem == 1 { bytes.extend_from_slice(format!("{}", read_bits(bits, &mut pos, 4)?).as_bytes()); }
            }
            2 => {
                let cc = if ver <= 9 { 9 } else { 11 };
                let mut rem = read_bits(bits, &mut pos, cc)? as usize;
                while rem >= 2 {
                    let v = read_bits(bits, &mut pos, 11)? as usize;
                    if v / 45 >= ALPHA.len() { return None; }
                    bytes.push(ALPHA[v / 45]); bytes.push(ALPHA[v % 45]); rem -= 2;
                }
                if rem == 1 {
                    let v = read_bits(bits, &mut pos, 6)? as usize;
                    if v >= ALPHA.len() { return None; }
                    bytes.push(ALPHA[v]);
                }
            }
            4 => {
                let cc = if ver <= 9 { 8 } else { 16 };
                let len = read_bits(bits, &mut pos, cc)? as usize;
                for _ in 0..len { bytes.push(read_bits(bits, &mut pos, 8)? as u8); }
            }
            _ => break,
        }
    }
    if bytes.is_empty() { return None; }
    String::from_utf8(bytes).ok()
}

/// Decodes the first QR code found in top-down BGRA pixels (`w × h`), or `None` if absent/unreadable.
pub(crate) fn decode_bgra(w: i32, h: i32, bgra: &[u8]) -> Option<String> {
    if w < 21 || h < 21 || bgra.len() < (w as usize) * (h as usize) * 4 { return None; }
    let (wu, hu) = (w as usize, h as usize);
    let gray: Vec<u8> = bgra.chunks_exact(4).take(wu * hu)
        .map(|p| ((p[2] as u32 * 299 + p[1] as u32 * 587 + p[0] as u32 * 114) / 1000) as u8).collect();
    let thr = otsu_threshold(&gray);
    let bin: Vec<u8> = gray.iter().map(|&v| u8::from(v <= thr)).collect();
    let finders = find_finders(&bin, wu, hu);
    let (tl, tr, bl, mod_sz) = order_finders(&finders)?;
    let span_x = ((tr.0 - tl.0).hypot(tr.1 - tl.1)) / mod_sz;
    let span_y = ((bl.0 - tl.0).hypot(bl.1 - tl.1)) / mod_sz;
    let n_est = ((span_x + span_y) * 0.5 + 7.0).round() as i32;
    let ver = ((n_est - 17) as f32 / 4.0).round().clamp(1.0, 10.0) as usize;
    let n = 17 + 4 * ver;
    let ex = ((tr.0 - tl.0) / (n - 7) as f32, (tr.1 - tl.1) / (n - 7) as f32);
    let ey = ((bl.0 - tl.0) / (n - 7) as f32, (bl.1 - tl.1) / (n - 7) as f32);
    let org = (tl.0 - 3.0 * ex.0 - 3.0 * ey.0, tl.1 - 3.0 * ex.1 - 3.0 * ey.1);
    let mut grid = vec![0u8; n * n];
    for r in 0..n {
        for c in 0..n {
            let sx = (org.0 + c as f32 * ex.0 + r as f32 * ey.0).round() as i32;
            let sy = (org.1 + c as f32 * ex.1 + r as f32 * ey.1).round() as i32;
            if (0..w).contains(&sx) && (0..h).contains(&sy) { grid[r * n + c] = bin[sy as usize * wu + sx as usize]; }
        }
    }
    let mut fmt = 0u16;
    for &(r, c) in &[(8,0),(8,1),(8,2),(8,3),(8,4),(8,5),(8,7),(8,8),(7,8),(5,8),(4,8),(3,8),(2,8),(1,8),(0,8)] {
        fmt = (fmt << 1) | grid[r * n + c] as u16;
    }
    let mask = decode_format(fmt)?;
    decode_bitstream(&extract_bits(&grid, n, ver, mask), ver)
}

#[cfg(test)] pub(super) fn is_function_for_test(n: usize, ver: usize, r: usize, c: usize) -> bool { is_function(n, ver, r, c) }
#[cfg(test)] pub(super) fn mask_bit_for_test(mask: u8, r: usize, c: usize) -> bool { mask_bit(mask, r, c) }
