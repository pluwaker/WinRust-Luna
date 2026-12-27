//! Versioned Luna profile schema (v2 with v1 auto-migration), parser, and serializer.
use std::{collections::BTreeMap, fmt};

use super::presets::preset_widgets;
pub use super::schema_widget::{Anchor, GRID_ROWS, LEFT_COLS, RIGHT_COLS, WidgetInstance, WidgetKind, is_safe_id, unescape_val, validate_no_overlap};
use super::schema_widget::{fmt_widget, validate_widget};
use super::stacks::{StackGroup, fmt_stacks, parse_stack_entries, validate_stacks};

pub const SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrevSnapshot {
    pub style: String,
    pub floating: bool,
    pub side: String,
    pub bar_opacity: u8,
    pub corners: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub schema_version: u32,
    pub enabled: bool,
    pub profile_id: String,
    pub clock_widget: bool,
    pub prev: Option<PrevSnapshot>,
    pub revision: u64,
    pub widgets: Vec<WidgetInstance>,
    pub stacks: Vec<StackGroup>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            profile_id: "luna05".into(),
            clock_widget: true,
            prev: None,
            revision: 0,
            widgets: Vec::new(),
            stacks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Malformed(String),
    UnsupportedVersion(u32),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Malformed(msg) => write!(f, "malformed luna profile: {msg}"),
            ParseError::UnsupportedVersion(v) => write!(f, "unsupported luna schema version {v}"),
        }
    }
}

impl std::error::Error for ParseError {}

fn parse_bool(key: &str, val: &str) -> Result<bool, ParseError> {
    match val {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(ParseError::Malformed(format!("invalid bool for {key}: {val}"))),
    }
}

fn parse_widget_entry(raw: &BTreeMap<String, String>, idx: usize) -> Result<WidgetInstance, ParseError> {
    let get = |f: &str| raw.get(f).map(String::as_str);
    let req = |f: &str| get(f).ok_or_else(|| ParseError::Malformed(format!("missing w.{idx}.{f}")));
    let parse_u8 = |f: &str, v: &str| v.parse::<u8>().map_err(|_| ParseError::Malformed(format!("bad w.{idx}.{f}: {v}")));
    let kind = WidgetKind::parse(req("kind")?).ok_or_else(|| ParseError::Malformed(format!("bad w.{idx}.kind")))?;
    let anchor = Anchor::parse(req("anchor")?).ok_or_else(|| ParseError::Malformed(format!("bad w.{idx}.anchor")))?;
    let w = WidgetInstance {
        id: req("id")?.to_string(),
        kind,
        anchor,
        col: parse_u8("col", req("col")?)?,
        row: parse_u8("row", req("row")?)?,
        w: parse_u8("w", req("w")?)?,
        h: parse_u8("h", req("h")?)?,
        visible: match get("visible") { Some(v) => parse_bool("visible", v)?, None => true },
        content_id: get("content_id").unwrap_or("").to_string(),
        asset_id: get("asset_id").unwrap_or("").to_string(),
        crop_x: match get("crop_x") { Some(v) => parse_u8("crop_x", v)?, None => 50 },
        crop_y: match get("crop_y") { Some(v) => parse_u8("crop_y", v)?, None => 50 },
        zoom: match get("zoom") {
            Some(v) => v.parse::<u16>().map_err(|_| ParseError::Malformed(format!("bad w.{idx}.zoom: {v}")))?,
            None => 100,
        },
        title: get("title").map(unescape_val).unwrap_or_default(),
        pos_x_dip: match get("x") {
            Some(v) => Some(v.parse::<i32>().map_err(|_| ParseError::Malformed(format!("bad w.{idx}.x: {v}")))?),
            None => None,
        },
        pos_y_dip: match get("y") {
            Some(v) => Some(v.parse::<i32>().map_err(|_| ParseError::Malformed(format!("bad w.{idx}.y: {v}")))?),
            None => None,
        },
    };
    validate_widget(&w).map_err(ParseError::Malformed)?;
    Ok(w)
}

/// Parses `profile.txt` (v1 auto-migrates to v2 with preset widgets; rejects `0` and `> SCHEMA_VERSION`).
pub fn parse_profile(text: &str) -> Result<Profile, ParseError> {
    let mut version = None;
    let mut p = Profile::default();
    let (mut ps, mut pf, mut pd, mut po, mut pc) = (None, None, None, None, None);
    let mut raw_widgets: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    let mut raw_stacks: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else {
            return Err(ParseError::Malformed(format!("expected key=value: {line}")));
        };
        let (k, v) = (k.trim(), v.trim());
        if let Some(rest) = k.strip_prefix("w.") {
            if let Some((idx_s, field)) = rest.split_once('.') {
                let idx = idx_s.parse::<usize>().map_err(|_| ParseError::Malformed(format!("bad widget index: {idx_s}")))?;
                raw_widgets.entry(idx).or_default().insert(field.to_string(), v.to_string());
                continue;
            }
        }
        if let Some(rest) = k.strip_prefix("st.") {
            if let Some((idx_s, field)) = rest.split_once('.') {
                let idx = idx_s.parse::<usize>().map_err(|_| ParseError::Malformed(format!("bad stack index: {idx_s}")))?;
                raw_stacks.entry(idx).or_default().insert(field.to_string(), v.to_string());
                continue;
            }
        }
        match k {
            "schema_version" => {
                let n = v.parse::<u32>().map_err(|_| ParseError::Malformed(format!("bad schema_version: {v}")))?;
                if n == 0 || n > SCHEMA_VERSION { return Err(ParseError::UnsupportedVersion(n)); }
                version = Some(n);
            }
            "enabled" => p.enabled = parse_bool(k, v)?,
            "profile_id" => {
                if !is_safe_id(v) { return Err(ParseError::Malformed(format!("invalid profile_id: {v}"))); }
                p.profile_id = v.to_string();
            }
            "clock_widget" => p.clock_widget = parse_bool(k, v)?,
            "revision" => {
                p.revision = v.parse::<u64>().map_err(|_| ParseError::Malformed(format!("bad revision: {v}")))?;
            }
            "prev.style" => ps = Some(v.to_string()),
            "prev.floating" => pf = Some(parse_bool(k, v)?),
            "prev.side" => pd = Some(v.to_string()),
            "prev.bar_opacity" => {
                let n = v.parse::<u8>().map_err(|_| ParseError::Malformed(format!("bad prev.bar_opacity: {v}")))?;
                po = Some(n.min(100));
            }
            "prev.corners" => pc = Some(v.to_string()),
            _ => {}
        }
    }
    let ver = version.ok_or_else(|| ParseError::Malformed("missing schema_version".into()))?;
    if ps.is_some() || pf.is_some() || pd.is_some() || po.is_some() || pc.is_some() {
        p.prev = Some(PrevSnapshot {
            style: ps.ok_or_else(|| ParseError::Malformed("missing prev.style".into()))?,
            floating: pf.ok_or_else(|| ParseError::Malformed("missing prev.floating".into()))?,
            side: pd.ok_or_else(|| ParseError::Malformed("missing prev.side".into()))?,
            bar_opacity: po.ok_or_else(|| ParseError::Malformed("missing prev.bar_opacity".into()))?,
            corners: pc.ok_or_else(|| ParseError::Malformed("missing prev.corners".into()))?,
        });
    }
    p.schema_version = SCHEMA_VERSION;
    if ver == 1 && raw_widgets.is_empty() {
        p.widgets = preset_widgets(&p.profile_id);
    } else {
        for (idx, map) in raw_widgets { p.widgets.push(parse_widget_entry(&map, idx)?); }
    }
    if !raw_stacks.is_empty() {
        p.stacks = parse_stack_entries(&raw_stacks)?;
        validate_stacks(&p.stacks, &p.widgets).map_err(ParseError::Malformed)?;
    }
    Ok(p)
}

/// Serializes a `Profile` to deterministic UTF-8 `key=value` lines (v2 format).
pub fn format_profile(p: &Profile) -> String {
    let mut out = format!(
        "schema_version={}\nenabled={}\nprofile_id={}\nclock_widget={}\nrevision={}\n",
        SCHEMA_VERSION, u8::from(p.enabled), p.profile_id.trim(), u8::from(p.clock_widget), p.revision,
    );
    if let Some(prev) = &p.prev {
        out.push_str(&format!(
            "prev.style={}\nprev.floating={}\nprev.side={}\nprev.bar_opacity={}\nprev.corners={}\n",
            prev.style.trim(), u8::from(prev.floating), prev.side.trim(), prev.bar_opacity.min(100), prev.corners.trim(),
        ));
    }
    for (idx, w) in p.widgets.iter().enumerate() { fmt_widget(&mut out, idx, w); }
    fmt_stacks(&mut out, &p.stacks);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snap() -> PrevSnapshot {
        PrevSnapshot { style: "normal".into(), floating: false, side: "bottom".into(), bar_opacity: 85, corners: "round".into() }
    }

    #[test]
    fn v2_profile_round_trips_widgets_and_escapes_title() {
        let mut w = WidgetInstance::new("notes", WidgetKind::Notes, Anchor::Left, 0, 3, 2, 2);
        w.title = "Line 1\nKey=Val\\End".into();
        w.content_id = "notes-main".into();
        let p = Profile {
            schema_version: SCHEMA_VERSION, enabled: true, profile_id: "luna05".into(),
            clock_widget: false, prev: Some(sample_snap()), revision: 7, widgets: vec![w], stacks: Vec::new(),
        };
        let text = format!("\u{FEFF}# comment\n{}future_key=hello\n", format_profile(&p));
        assert!(!text.contains("st.0."));
        assert_eq!(parse_profile(&text).unwrap(), p);
    }

    #[test]
    fn v1_migrates_to_v2_and_hydrates_preset_widgets() {
        let v1 = "schema_version=1\nenabled=1\nprofile_id=aurora\nclock_widget=1\n";
        let p = parse_profile(v1).unwrap();
        assert_eq!(p.schema_version, SCHEMA_VERSION);
        assert_eq!(p.widgets.len(), 5);
        assert_eq!(p.widgets[0].id, "weather");
    }

    #[test]
    fn parse_rejects_future_schema_traversal_and_bad_sizes() {
        assert_eq!(parse_profile("schema_version=99\nenabled=1\nprofile_id=luna05\n"), Err(ParseError::UnsupportedVersion(99)));
        assert_eq!(parse_profile("schema_version=0\nenabled=1\n"), Err(ParseError::UnsupportedVersion(0)));
        assert!(matches!(parse_profile("enabled=1\n"), Err(ParseError::Malformed(_))));
        assert!(matches!(parse_profile("schema_version=2\nprofile_id=../evil\n"), Err(ParseError::Malformed(_))));
        let bad_asset = "schema_version=2\nprofile_id=luna05\nw.0.id=p1\nw.0.kind=photo\nw.0.anchor=left\nw.0.col=0\nw.0.row=0\nw.0.w=1\nw.0.h=1\nw.0.asset_id=..\\secret.png\n";
        assert!(matches!(parse_profile(bad_asset), Err(ParseError::Malformed(_))));
        let bad_size = "schema_version=2\nprofile_id=luna05\nw.0.id=m1\nw.0.kind=month\nw.0.anchor=right\nw.0.col=0\nw.0.row=0\nw.0.w=1\nw.0.h=1\n";
        assert!(matches!(parse_profile(bad_size), Err(ParseError::Malformed(_))));
    }
}
