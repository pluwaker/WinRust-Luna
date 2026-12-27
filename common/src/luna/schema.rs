//! Versioned Luna profile schema, parser, and deterministic serializer.
use std::fmt;

pub const SCHEMA_VERSION: u32 = 1;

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
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            profile_id: "luna05".into(),
            clock_widget: true,
            prev: None,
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

/// Parses `profile.txt`, rejecting malformed fields and future `schema_version > SCHEMA_VERSION`.
pub fn parse_profile(text: &str) -> Result<Profile, ParseError> {
    let mut version = None;
    let mut p = Profile::default();
    let (mut ps, mut pf, mut pd, mut po, mut pc) = (None, None, None, None, None);
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else {
            return Err(ParseError::Malformed(format!("expected key=value: {line}")));
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "schema_version" => {
                let n = v.parse::<u32>().map_err(|_| ParseError::Malformed(format!("bad schema_version: {v}")))?;
                if n == 0 || n > SCHEMA_VERSION { return Err(ParseError::UnsupportedVersion(n)); }
                version = Some(n);
            }
            "enabled" => p.enabled = parse_bool(k, v)?,
            "profile_id" => {
                if v.is_empty() { return Err(ParseError::Malformed("empty profile_id".into())); }
                p.profile_id = v.to_string();
            }
            "clock_widget" => p.clock_widget = parse_bool(k, v)?,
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
    p.schema_version = version.ok_or_else(|| ParseError::Malformed("missing schema_version".into()))?;
    let any_prev = ps.is_some() || pf.is_some() || pd.is_some() || po.is_some() || pc.is_some();
    if any_prev {
        p.prev = Some(PrevSnapshot {
            style: ps.ok_or_else(|| ParseError::Malformed("missing prev.style".into()))?,
            floating: pf.ok_or_else(|| ParseError::Malformed("missing prev.floating".into()))?,
            side: pd.ok_or_else(|| ParseError::Malformed("missing prev.side".into()))?,
            bar_opacity: po.ok_or_else(|| ParseError::Malformed("missing prev.bar_opacity".into()))?,
            corners: pc.ok_or_else(|| ParseError::Malformed("missing prev.corners".into()))?,
        });
    }
    Ok(p)
}

/// Serializes a `Profile` to deterministic UTF-8 `key=value` lines.
pub fn format_profile(p: &Profile) -> String {
    let mut out = format!(
        "schema_version={}\nenabled={}\nprofile_id={}\nclock_widget={}\n",
        p.schema_version,
        u8::from(p.enabled),
        p.profile_id.trim(),
        u8::from(p.clock_widget),
    );
    if let Some(prev) = &p.prev {
        out.push_str(&format!(
            "prev.style={}\nprev.floating={}\nprev.side={}\nprev.bar_opacity={}\nprev.corners={}\n",
            prev.style.trim(),
            u8::from(prev.floating),
            prev.side.trim(),
            prev.bar_opacity.min(100),
            prev.corners.trim(),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snap() -> PrevSnapshot {
        PrevSnapshot { style: "normal".into(), floating: false, side: "bottom".into(), bar_opacity: 85, corners: "round".into() }
    }

    #[test]
    fn profile_round_trips_and_ignores_unknown_keys() {
        let p = Profile {
            schema_version: SCHEMA_VERSION,
            enabled: true,
            profile_id: "luna05".into(),
            clock_widget: false,
            prev: Some(sample_snap()),
        };
        let text = format!("\u{FEFF}# comment\n{}future_key=hello\n", format_profile(&p));
        assert_eq!(parse_profile(&text).unwrap(), p);
        let no_prev = Profile { prev: None, ..Profile::default() };
        assert_eq!(parse_profile(&format_profile(&no_prev)).unwrap(), no_prev);
    }

    #[test]
    fn parse_rejects_future_schema_and_malformed_input() {
        assert_eq!(
            parse_profile("schema_version=99\nenabled=1\nprofile_id=luna05\n"),
            Err(ParseError::UnsupportedVersion(99))
        );
        assert_eq!(
            parse_profile("schema_version=0\nenabled=1\n"),
            Err(ParseError::UnsupportedVersion(0))
        );
        assert!(matches!(parse_profile("enabled=1\n"), Err(ParseError::Malformed(_))));
        assert!(matches!(parse_profile("schema_version=1\nenabled=maybe\n"), Err(ParseError::Malformed(_))));
        assert!(matches!(parse_profile("schema_version=1\nprev.style=normal\n"), Err(ParseError::Malformed(_))));
        assert!(matches!(parse_profile("schema_version=1\nbadline\n"), Err(ParseError::Malformed(_))));
    }
}
