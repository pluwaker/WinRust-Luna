//! Anonymized track-switch latency trace CSV (ring-capped, no raw titles/artists).
use std::{io, path::{Path, PathBuf}};

use sha2::{Digest, Sha256};

use crate::style::write_atomic_bytes;

pub const TRACE_CAP: usize = 500;
const TRACE_FILE: &str = "trace.csv";
const CSV_HEADER: &str = "generation,track_hash8,events_coalesced,props_us,cover_us,cover_cache_hit,publish_us,total_us,at_utc_ms";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackSwitchTrace {
    pub generation: u64,
    pub track_hash8: String,
    pub events_coalesced: u32,
    pub props_us: u64,
    pub cover_us: u64,
    pub cover_cache_hit: bool,
    pub publish_us: u64,
    pub total_us: u64,
    pub at_utc_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TraceStats {
    pub count: usize,
    pub p50_us: u64,
    pub p95_us: u64,
    pub max_us: u64,
    pub cover_hit_pct: u8,
}

/// Returns an anonymized 8-char lowercase hex hash derived from `track_key` (never raw text).
pub fn hash8_of(track_key: &str) -> String {
    let k = track_key.trim();
    if k.len() >= 8 && k[..8].bytes().all(|b| b.is_ascii_hexdigit()) {
        return k[..8].to_ascii_lowercase();
    }
    let digest = Sha256::digest(k.as_bytes());
    format!("{:02x}{:02x}{:02x}{:02x}", digest[0], digest[1], digest[2], digest[3])
}

pub fn trace_path() -> Option<PathBuf> {
    super::dir().map(|d| d.join("media").join(TRACE_FILE))
}

fn format_row(t: &TrackSwitchTrace) -> String {
    let h = hash8_of(&t.track_hash8);
    format!(
        "{},{h},{},{},{},{},{},{},{}",
        t.generation, t.events_coalesced, t.props_us, t.cover_us,
        u8::from(t.cover_cache_hit), t.publish_us, t.total_us, t.at_utc_ms,
    )
}

pub fn parse_row(line: &str) -> Option<TrackSwitchTrace> {
    let p: Vec<&str> = line.trim().split(',').collect();
    if p.len() != 9 { return None; }
    Some(TrackSwitchTrace {
        generation: p[0].parse().ok()?,
        track_hash8: p[1].to_string(),
        events_coalesced: p[2].parse().ok()?,
        props_us: p[3].parse().ok()?,
        cover_us: p[4].parse().ok()?,
        cover_cache_hit: p[5] == "1",
        publish_us: p[6].parse().ok()?,
        total_us: p[7].parse().ok()?,
        at_utc_ms: p[8].parse().ok()?,
    })
}

pub fn append_trace_in(d: &Path, entry: &TrackSwitchTrace) -> io::Result<()> {
    let path = d.join("media").join(TRACE_FILE);
    let mut rows: Vec<String> = match std::fs::read_to_string(&path) {
        Ok(text) => text.lines().skip(1).filter(|l| !l.trim().is_empty()).map(str::to_string).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    rows.push(format_row(entry));
    if rows.len() > TRACE_CAP {
        let drop_n = rows.len() - TRACE_CAP;
        rows.drain(0..drop_n);
    }
    let mut out = String::with_capacity(CSV_HEADER.len() + 1 + rows.len() * 64);
    out.push_str(CSV_HEADER);
    out.push('\n');
    for r in &rows { out.push_str(r); out.push('\n'); }
    write_atomic_bytes(&path, out.as_bytes())
}

pub fn append_trace(entry: &TrackSwitchTrace) -> io::Result<()> {
    let d = super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?;
    append_trace_in(&d, entry)
}

pub fn summarize_traces(entries: &[TrackSwitchTrace]) -> TraceStats {
    if entries.is_empty() { return TraceStats::default(); }
    let mut totals: Vec<u64> = entries.iter().map(|e| e.total_us).collect();
    totals.sort_unstable();
    let pct = |num: usize, den: usize| -> u64 {
        let idx = ((totals.len() - 1) * num + den / 2) / den;
        totals[idx.min(totals.len() - 1)]
    };
    let hits = entries.iter().filter(|e| e.cover_cache_hit).count();
    TraceStats {
        count: entries.len(),
        p50_us: pct(50, 100),
        p95_us: pct(95, 100),
        max_us: *totals.last().unwrap(),
        cover_hit_pct: ((hits * 100 + entries.len() / 2) / entries.len()).min(100) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_anonymizes_caps_at_500_and_computes_stats() {
        let d = std::env::temp_dir().join(format!("winrust-luna-trace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let secret_hash = hash8_of("Secret Artist - Private Title");
        assert_eq!(secret_hash.len(), 8);
        assert!(secret_hash.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(hash8_of("AABBCCDD11223344"), "aabbccdd");

        for i in 0..510u64 {
            append_trace_in(&d, &TrackSwitchTrace {
                generation: i, track_hash8: "Secret Artist - Private Title".into(),
                events_coalesced: 2, props_us: 100, cover_us: 200,
                cover_cache_hit: i % 2 == 0, publish_us: 50, total_us: i * 10, at_utc_ms: 1000 + i,
            }).unwrap();
        }
        let csv = std::fs::read_to_string(d.join("media").join(TRACE_FILE)).unwrap();
        assert!(!csv.contains("Secret") && !csv.contains("Private"));
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], CSV_HEADER);
        assert_eq!(lines.len(), TRACE_CAP + 1);
        let parsed: Vec<TrackSwitchTrace> = lines.iter().skip(1).filter_map(|l| parse_row(l)).collect();
        assert_eq!(parsed[0].generation, 10);
        assert_eq!(parsed.last().unwrap().generation, 509);
        let stats = summarize_traces(&parsed);
        assert_eq!(stats.count, TRACE_CAP);
        assert_eq!(stats.max_us, 5090);
        assert_eq!(stats.cover_hit_pct, 50);
        assert!(stats.p50_us >= 2500 && stats.p50_us <= 2600);
        assert!(stats.p95_us >= 4800 && stats.p95_us <= 4900);
        let _ = std::fs::remove_dir_all(&d);
    }
}
