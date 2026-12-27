//! LRC / plain TXT lyrics parser, binary-search sync, and per-track local bindings.
use std::{io, path::{Path, PathBuf}};

use crate::style::write_atomic_bytes;
use super::schema_widget::is_safe_id;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricLine {
    pub at_ms: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LyricsData {
    /// Time-synced lines sorted stably by `at_ms`. Empty instrumental tags keep `text == ""`.
    Synced(Vec<LyricLine>),
    Plain(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsSource {
    LocalOnly,
    LocalThenLrclib,
}

pub(super) fn parse_stamp_ms(tag: &str) -> Option<i64> {
    let (m_s, rest) = tag.split_once(':')?;
    let mins: i64 = m_s.trim().parse().ok()?;
    if mins < 0 { return None; }
    let (sec_s, frac_ms) = match rest.split_once('.') {
        Some((s, f)) => {
            let f = f.trim();
            if f.is_empty() || f.len() > 3 || !f.bytes().all(|b| b.is_ascii_digit()) { return None; }
            let val: i64 = f.parse().ok()?;
            let ms = match f.len() { 1 => val * 100, 2 => val * 10, _ => val };
            (s, ms)
        }
        None => (rest, 0),
    };
    let secs: i64 = sec_s.trim().parse().ok()?;
    if !(0..60).contains(&secs) { return None; }
    Some(mins * 60_000 + secs * 1000 + frac_ms)
}

/// Parses LRC (with BOM, CRLF, `[offset:±ms]`, multi-timestamps, 1–3 digit ms) or plain TXT fallback.
/// Per LRC convention, positive `[offset:+ms]` shifts lyrics earlier (`effective = stamp - offset`, clamped `>= 0`).
/// Empty instrumental lines are kept with `text == ""`. Returns `None` if blank/whitespace only.
pub fn parse_lrc_or_txt(raw: &str) -> Option<LyricsData> {
    let text = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut offset_ms: i64 = 0;
    let mut synced: Vec<LyricLine> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut has_stamp = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() { continue; }
        if let Some(rest) = trimmed.strip_prefix("[offset:").and_then(|s| s.strip_suffix(']')) {
            if let Ok(v) = rest.trim().parse::<i64>() { offset_ms = v; }
            continue;
        }
        let mut cursor = trimmed;
        let mut stamps = Vec::new();
        while let Some(after) = cursor.strip_prefix('[') {
            let Some(close) = after.find(']') else { break };
            let tag = &after[..close];
            if let Some(ms) = parse_stamp_ms(tag) {
                stamps.push(ms);
                cursor = &after[close + 1..];
            } else {
                break;
            }
        }
        if !stamps.is_empty() {
            has_stamp = true;
            let lyric = cursor.trim().to_string();
            for ms in stamps {
                synced.push(LyricLine { at_ms: ms, text: lyric.clone() });
            }
        } else if !(trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains(':')) {
            plain.push(trimmed.to_string());
        }
    }

    if has_stamp {
        for l in &mut synced { l.at_ms = l.at_ms.saturating_sub(offset_ms).max(0); }
        synced.sort_by_key(|l| l.at_ms); // stable sort preserves order for equal timestamps
        Some(LyricsData::Synced(synced))
    } else if !plain.is_empty() {
        Some(LyricsData::Plain(plain))
    } else {
        None
    }
}

/// Binary-search lookup for active line index at `pos_ms` (`None` before first stamp, never wraps past end).
pub fn active_line_index(lines: &[LyricLine], pos_ms: i64) -> Option<usize> {
    let idx = lines.partition_point(|l| l.at_ms <= pos_ms);
    if idx == 0 { None } else { Some(idx - 1) }
}

fn lyrics_path(d: &Path, track_key: &str, ext: &str) -> io::Result<PathBuf> {
    if !is_safe_id(track_key) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe track_key"));
    }
    Ok(d.join("lyrics").join(format!("{track_key}.{ext}")))
}

pub fn load_bound_lyrics_in(d: &Path, track_key: &str) -> Option<String> {
    for ext in ["lrc", "txt"] {
        if let Ok(p) = lyrics_path(d, track_key, ext) {
            if let Ok(t) = std::fs::read_to_string(p) { return Some(t); }
        }
    }
    None
}

pub fn save_bound_lyrics_in(d: &Path, track_key: &str, raw_text: &str) -> io::Result<()> {
    let synced = matches!(parse_lrc_or_txt(raw_text), Some(LyricsData::Synced(_)));
    let (ext, old_ext) = if synced { ("lrc", "txt") } else { ("txt", "lrc") };
    let target = lyrics_path(d, track_key, ext)?;
    write_atomic_bytes(&target, raw_text.as_bytes())?;
    if let Ok(stale) = lyrics_path(d, track_key, old_ext) {
        let _ = std::fs::remove_file(stale);
    }
    Ok(())
}

pub fn load_lyrics_source_in(d: &Path) -> LyricsSource {
    match std::fs::read_to_string(d.join("lyrics").join("source.txt")).ok().as_deref().map(str::trim) {
        Some("local_only") => LyricsSource::LocalOnly,
        _ => LyricsSource::LocalThenLrclib,
    }
}

pub fn save_lyrics_source_in(d: &Path, src: LyricsSource) -> io::Result<()> {
    let s = match src { LyricsSource::LocalOnly => "local_only", LyricsSource::LocalThenLrclib => "local_then_lrclib" };
    write_atomic_bytes(&d.join("lyrics").join("source.txt"), s.as_bytes())
}

pub fn load_bound_lyrics(track_key: &str) -> Option<String> {
    super::dir().and_then(|d| load_bound_lyrics_in(&d, track_key))
}

pub fn save_bound_lyrics(track_key: &str, raw_text: &str) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_bound_lyrics_in(&d, track_key, raw_text)
}

pub fn load_lyrics_source() -> LyricsSource {
    super::dir().map(|d| load_lyrics_source_in(&d)).unwrap_or(LyricsSource::LocalThenLrclib)
}

pub fn save_lyrics_source(src: LyricsSource) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    save_lyrics_source_in(&d, src)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_test_lrc_matches_exact_marks_and_backward_seek() {
        let raw = "[00:01.00]Метка 1\r\n[00:10.00]Метка 2\r\n[00:41.00]Метка 3\r\n[00:43.00]Метка 4\r\n[01:00.00]Метка 5\r\n";
        let Some(LyricsData::Synced(lines)) = parse_lrc_or_txt(raw) else { panic!("expected synced") };
        assert_eq!(active_line_index(&lines, 0), None);
        let at = |ms| lines[active_line_index(&lines, ms).unwrap()].text.as_str();
        assert_eq!(at(1_000), "Метка 1");
        assert_eq!(at(10_000), "Метка 2");
        assert_eq!(at(41_000), "Метка 3");
        assert_eq!(at(43_000), "Метка 4");
        assert_eq!(at(60_000), "Метка 5");
        assert_eq!(at(120_000), "Метка 5"); // never wraps
        assert_eq!(at(10_000), "Метка 2"); // backward seek
    }

    #[test]
    fn bom_offset_multi_stamp_empty_line_and_plain_txt() {
        let raw = "\u{FEFF}[ar:Test]\n[offset:+500]\n[00:03.5][00:10.050]Chorus\n[00:05.00]\n[00:05.00]Eq1\n[00:05.00]Eq2\n";
        let Some(LyricsData::Synced(lines)) = parse_lrc_or_txt(raw) else { panic!("expected synced") };
        assert_eq!(lines[0], LyricLine { at_ms: 3_000, text: "Chorus".into() });
        assert_eq!(lines[1], LyricLine { at_ms: 4_500, text: "".into() });
        assert_eq!(lines[2].text, "Eq1");
        assert_eq!(lines[3].text, "Eq2"); // stable sort preserves order
        assert_eq!(lines[4], LyricLine { at_ms: 9_550, text: "Chorus".into() });
        assert_eq!(parse_lrc_or_txt("Hello\nWorld\n"), Some(LyricsData::Plain(vec!["Hello".into(), "World".into()])));
        assert_eq!(parse_lrc_or_txt("  \r\n  "), None);
    }

    #[test]
    fn bind_round_trip_source_and_traversal_rejection() {
        let d = std::env::temp_dir().join(format!("winrust-luna-lyrics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        save_bound_lyrics_in(&d, "track1", "[00:01.00]Hi").unwrap();
        assert_eq!(load_bound_lyrics_in(&d, "track1").as_deref(), Some("[00:01.00]Hi"));
        save_bound_lyrics_in(&d, "track1", "Plain text").unwrap(); // replaces .lrc with .txt
        assert_eq!(load_bound_lyrics_in(&d, "track1").as_deref(), Some("Plain text"));
        assert!(!d.join("lyrics").join("track1.lrc").exists());
        assert!(save_bound_lyrics_in(&d, "../evil", "x").is_err());
        assert!(load_bound_lyrics_in(&d, "a/b").is_none());
        save_lyrics_source_in(&d, LyricsSource::LocalOnly).unwrap();
        assert_eq!(load_lyrics_source_in(&d), LyricsSource::LocalOnly);
        let _ = std::fs::remove_dir_all(&d);
    }
}
