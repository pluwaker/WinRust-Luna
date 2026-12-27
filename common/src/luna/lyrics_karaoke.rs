//! Word-level karaoke lyrics parser (Enhanced LRC `<mm:ss.xx>word`) and weighted line sweep.
use super::lyrics::{LyricLine, parse_stamp_ms};

const DEFAULT_LAST_LINE_MS: i64 = 4_000;
const MAX_LINE_DURATION_MS: i64 = 12_000;

#[derive(Clone, Debug, PartialEq)]
pub struct WordSpan {
    pub text: String,
    /// `0.0` unplayed -> `1.0` played.
    pub progress: f32,
}

/// Removes valid Enhanced LRC inline timestamp tags (`<mm:ss.xx>`, `<m:ss.xxx>`) while preserving plain text.
pub fn strip_word_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('>') {
            let tag = &after[..close];
            if parse_stamp_ms(tag).is_some() {
                rest = &after[close + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Parses inline `<timestamp>word` segments into `(start_ms, end_ms_opt, word)`.
/// Returns `None` if no valid inline timestamp tags exist on the line.
fn parse_enhanced_words(text: &str, line_at_ms: i64, line_end_ms: i64) -> Option<Vec<(i64, i64, String)>> {
    let mut stamps: Vec<(i64, String)> = Vec::new();
    let mut saw_tag = false;
    let mut cur_at = line_at_ms;
    let mut buf = String::new();
    let mut rest = text;

    while let Some(open) = rest.find('<') {
        buf.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('>') {
            let tag = &after[..close];
            if let Some(ms) = parse_stamp_ms(tag) {
                if saw_tag || !buf.trim().is_empty() {
                    stamps.push((cur_at, buf.trim().to_string()));
                }
                buf.clear();
                cur_at = ms;
                saw_tag = true;
                rest = &after[close + 1..];
                continue;
            }
        }
        buf.push('<');
        rest = after;
    }
    if !saw_tag { return None; }
    buf.push_str(rest);
    stamps.push((cur_at, buf.trim().to_string()));

    let mut out = Vec::new();
    for i in 0..stamps.len() {
        let (start, ref raw_chunk) = stamps[i];
        if raw_chunk.is_empty() { continue; }
        let next_start = stamps.get(i + 1).map(|(ms, _)| *ms).unwrap_or(line_end_ms);
        let end = next_start.max(start);
        let sub_words: Vec<&str> = raw_chunk.split_whitespace().collect();
        if sub_words.len() == 1 {
            out.push((start, end, sub_words[0].to_string()));
        } else {
            let weights: Vec<f64> = sub_words.iter().map(|w| w.chars().count().max(1) as f64).collect();
            let total_w: f64 = weights.iter().sum();
            let dur = (end - start) as f64;
            let mut acc = 0.0;
            for (word, wt) in sub_words.into_iter().zip(weights) {
                let ws = start + (dur * (acc / total_w)).round() as i64;
                acc += wt;
                let we = start + (dur * (acc / total_w)).round() as i64;
                out.push((ws, we.max(ws), word.to_string()));
            }
        }
    }
    Some(out)
}

fn line_end_ms(lines: &[LyricLine], idx: usize, track_len_ms: i64) -> i64 {
    let start = lines[idx].at_ms;
    let raw_end = if idx + 1 < lines.len() && lines[idx + 1].at_ms > start {
        lines[idx + 1].at_ms
    } else if track_len_ms > start {
        track_len_ms
    } else {
        start.saturating_add(DEFAULT_LAST_LINE_MS)
    };
    raw_end.min(start.saturating_add(MAX_LINE_DURATION_MS)).max(start)
}

fn plain_weighted_words(text: &str, start_ms: i64, end_ms: i64) -> Vec<(i64, i64, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() { return Vec::new(); }
    let weights: Vec<f64> = words.iter().map(|w| w.chars().count().max(1) as f64).collect();
    let total_w: f64 = weights.iter().sum();
    let dur = (end_ms - start_ms).max(0) as f64;
    let mut acc = 0.0;
    let mut out = Vec::with_capacity(words.len());
    for (word, wt) in words.into_iter().zip(weights) {
        let ws = start_ms + (dur * (acc / total_w)).round() as i64;
        acc += wt;
        let we = start_ms + (dur * (acc / total_w)).round() as i64;
        out.push((ws, we.max(ws), word.to_string()));
    }
    out
}

/// Computes per-word karaoke progress (`0.0..=1.0`) for `lines[idx]` at `pos_ms`.
/// Uses Enhanced LRC inline `<mm:ss.xx>` timestamps when present; otherwise interpolates smoothly
/// weighted by character length between `lines[idx].at_ms` and next line (or `track_len_ms`, capped at 12 s).
pub fn active_line_words(lines: &[LyricLine], idx: usize, pos_ms: i64, track_len_ms: i64) -> Vec<WordSpan> {
    let Some(line) = lines.get(idx) else { return Vec::new(); };
    let start = line.at_ms;
    let end = line_end_ms(lines, idx, track_len_ms);
    let timed = parse_enhanced_words(&line.text, start, end)
        .unwrap_or_else(|| plain_weighted_words(&line.text, start, end));
    if timed.is_empty() { return Vec::new(); }

    let eff_end = timed.last().map(|(_, e, _)| (*e).max(end)).unwrap_or(end);
    timed.into_iter().map(|(ws, we, text)| {
        let progress = if pos_ms < start {
            0.0
        } else if pos_ms >= eff_end {
            1.0
        } else if pos_ms <= ws {
            0.0
        } else if pos_ms >= we || we <= ws {
            1.0
        } else {
            ((pos_ms - ws) as f32 / (we - ws) as f32).clamp(0.0, 1.0)
        };
        WordSpan { text, progress }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::lyrics::{LyricsData, parse_lrc_or_txt};

    #[test]
    fn strip_word_tags_removes_valid_stamps_and_keeps_plain_brackets() {
        assert_eq!(strip_word_tags("<00:01.20>Hello <0:02.345>world <3"), "Hello world <3");
        assert_eq!(strip_word_tags("No tags here"), "No tags here");
    }

    #[test]
    fn enhanced_lrc_words_follow_exact_inline_timestamps() {
        let raw = "[00:01.00]<00:01.00>Hello <00:01.50>my <00:02.50>friend<00:03.50>\n[00:05.00]Next\n";
        let Some(LyricsData::Synced(lines)) = parse_lrc_or_txt(raw) else { panic!("synced") };
        let before = active_line_words(&lines, 0, 999, 10_000);
        assert!(before.iter().all(|w| w.progress == 0.0));
        assert_eq!(before.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["Hello", "my", "friend"]);

        let mid = active_line_words(&lines, 0, 1_250, 10_000);
        assert!((mid[0].progress - 0.5).abs() < 1e-3);
        assert_eq!(mid[1].progress, 0.0);
        assert_eq!(mid[2].progress, 0.0);

        let second = active_line_words(&lines, 0, 2_000, 10_000);
        assert_eq!(second[0].progress, 1.0);
        assert!((second[1].progress - 0.5).abs() < 1e-3);
        assert_eq!(second[2].progress, 0.0);

        let after = active_line_words(&lines, 0, 5_000, 10_000);
        assert!(after.iter().all(|w| w.progress == 1.0));
    }

    #[test]
    fn plain_synced_line_uses_char_weighted_sweep_and_12s_cap() {
        let lines = vec![
            LyricLine { at_ms: 1_000, text: "aa bbbbbbbb".into() }, // 2 vs 8 chars -> 20% / 80%
            LyricLine { at_ms: 21_000, text: "later".into() },      // capped to 12s -> end = 13_000
        ];
        // At 1_000 + 2_400 = 3_400 -> first word exactly done, second just starting.
        let w = active_line_words(&lines, 0, 3_400, 30_000);
        assert!((w[0].progress - 1.0).abs() < 1e-3);
        assert!(w[1].progress.abs() < 1e-3);

        // At 13_000 -> all 1.0 because of 12_000 ms cap.
        let done = active_line_words(&lines, 0, 13_000, 30_000);
        assert!(done.iter().all(|sp| sp.progress == 1.0));

        // Last line with no track length falls back to 4_000 ms.
        let last = active_line_words(&lines, 1, 23_000, 0);
        assert!((last[0].progress - 0.5).abs() < 1e-3);
        assert!(active_line_words(&lines, 9, 0, 0).is_empty());
    }
}
