//! Declarative custom widget builder templates (B13), strict validation, and atomic storage.
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};

use crate::style::write_atomic_bytes;
use super::schema_widget::{WidgetKind, escape_val, is_safe_id, unescape_val};

pub const TEMPLATE_SCHEMA_VERSION: u32 = 1;
pub const MAX_TEMPLATE_LAYERS: usize = 32;
pub const TEMPLATES_DIR: &str = "templates";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Text,
    DotClock,
    Shape,
    Progress,
    Action,
}

impl LayerKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text", Self::DotClock => "dot_clock", Self::Shape => "shape",
            Self::Progress => "progress", Self::Action => "action",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "text" => Some(Self::Text), "dot_clock" => Some(Self::DotClock), "shape" => Some(Self::Shape),
            "progress" => Some(Self::Progress), "action" => Some(Self::Action), _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerBinding {
    StaticText,
    TimeHm,
    DateShort,
    TrackTitle,
    TrackArtist,
    CpuPct,
    MemPct,
    TimerRemain,
    WeatherTemp,
}

impl LayerBinding {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::StaticText => "static_text", Self::TimeHm => "time_hm", Self::DateShort => "date_short",
            Self::TrackTitle => "track_title", Self::TrackArtist => "track_artist", Self::CpuPct => "cpu_pct",
            Self::MemPct => "mem_pct", Self::TimerRemain => "timer_remain", Self::WeatherTemp => "weather_temp",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "static_text" => Some(Self::StaticText), "time_hm" => Some(Self::TimeHm), "date_short" => Some(Self::DateShort),
            "track_title" => Some(Self::TrackTitle), "track_artist" => Some(Self::TrackArtist), "cpu_pct" => Some(Self::CpuPct),
            "mem_pct" => Some(Self::MemPct), "timer_remain" => Some(Self::TimerRemain), "weather_temp" => Some(Self::WeatherTemp),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerAction {
    None,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    OpenCalendar,
    TimerToggle,
}

impl LayerAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none", Self::MediaPlayPause => "media_play_pause", Self::MediaNext => "media_next",
            Self::MediaPrev => "media_prev", Self::OpenCalendar => "open_calendar", Self::TimerToggle => "timer_toggle",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "none" => Some(Self::None), "media_play_pause" => Some(Self::MediaPlayPause), "media_next" => Some(Self::MediaNext),
            "media_prev" => Some(Self::MediaPrev), "open_calendar" => Some(Self::OpenCalendar), "timer_toggle" => Some(Self::TimerToggle),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateLayer {
    pub name: String,
    pub kind: LayerKind,
    pub binding: LayerBinding,
    pub action: LayerAction,
    /// Normalized `[x, y, w, h]` in permille (`0..=1000`).
    pub bounds: [u16; 4],
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomTemplate {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub sizes: Vec<(u8, u8)>,
    pub layers: Vec<TemplateLayer>,
}

pub fn validate_template(t: &CustomTemplate) -> Result<(), String> {
    if t.schema_version == 0 || t.schema_version > TEMPLATE_SCHEMA_VERSION {
        return Err(format!("unsupported template schema_version: {}", t.schema_version));
    }
    if !is_safe_id(&t.id) { return Err(format!("unsafe template id: {}", t.id)); }
    if t.name.trim().is_empty() { return Err("template name cannot be empty".into()); }
    if t.sizes.is_empty() { return Err("template must declare at least one size".into()); }
    let allowed = WidgetKind::Custom.allowed_sizes();
    for sz in &t.sizes {
        if !allowed.contains(sz) { return Err(format!("disallowed custom widget size {}x{}", sz.0, sz.1)); }
    }
    if t.layers.len() > MAX_TEMPLATE_LAYERS {
        return Err(format!("template {} exceeds max {MAX_TEMPLATE_LAYERS} layers ({})", t.id, t.layers.len()));
    }
    for layer in &t.layers {
        let lname = layer.name.trim();
        if lname.is_empty() { return Err("layer name cannot be empty".into()); }
        let [x, y, w, h] = layer.bounds;
        if w == 0 || h == 0 || x > 1000 || y > 1000 || x.saturating_add(w) > 1000 || y.saturating_add(h) > 1000 {
            return Err(format!("layer '{lname}' bounds [{x},{y},{w},{h}] out of 0..=1000 range"));
        }
    }
    Ok(())
}

pub fn format_template(t: &CustomTemplate) -> String {
    let sizes = t.sizes.iter().map(|(w, h)| format!("{w}x{h}")).collect::<Vec<_>>().join(",");
    let mut out = format!(
        "schema_version={}\nid={}\nname={}\nsizes={sizes}\n",
        TEMPLATE_SCHEMA_VERSION, t.id.trim(), escape_val(t.name.trim()),
    );
    for (idx, l) in t.layers.iter().enumerate() {
        let [x, y, w, h] = l.bounds;
        out.push_str(&format!(
            "l.{idx}.name={}\nl.{idx}.kind={}\nl.{idx}.binding={}\nl.{idx}.action={}\nl.{idx}.bounds={x},{y},{w},{h}\n",
            escape_val(&l.name), l.kind.as_str(), l.binding.as_str(), l.action.as_str(),
        ));
        if !l.text.is_empty() { out.push_str(&format!("l.{idx}.text={}\n", escape_val(&l.text))); }
    }
    out
}

pub fn parse_template(text: &str) -> Result<CustomTemplate, String> {
    let (mut ver, mut id, mut name, mut sizes) = (None, String::new(), String::new(), Vec::new());
    let mut raw_layers: BTreeMap<usize, BTreeMap<String, String>> = BTreeMap::new();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else { return Err(format!("expected key=value: {line}")); };
        let (k, v) = (k.trim(), v.trim());
        if let Some(rest) = k.strip_prefix("l.") {
            let (idx_s, field) = rest.split_once('.').ok_or_else(|| format!("bad layer key: {k}"))?;
            let idx = idx_s.parse::<usize>().map_err(|_| format!("bad layer index: {idx_s}"))?;
            raw_layers.entry(idx).or_default().insert(field.to_string(), v.to_string());
            continue;
        }
        match k {
            "schema_version" => ver = Some(v.parse::<u32>().map_err(|_| format!("bad schema_version: {v}"))?),
            "id" => id = v.to_string(),
            "name" => name = unescape_val(v),
            "sizes" => {
                for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let (ws, hs) = item.split_once('x').ok_or_else(|| format!("bad size: {item}"))?;
                    sizes.push((ws.parse::<u8>().map_err(|_| format!("bad size: {item}"))?, hs.parse::<u8>().map_err(|_| format!("bad size: {item}"))?));
                }
            }
            _ => {}
        }
    }
    let schema_version = ver.ok_or_else(|| "missing schema_version".to_string())?;
    let mut layers = Vec::with_capacity(raw_layers.len());
    for (idx, map) in raw_layers {
        let req = |f: &str| map.get(f).map(String::as_str).ok_or_else(|| format!("missing l.{idx}.{f}"));
        let bvals: Vec<u16> = req("bounds")?.split(',').map(|s| s.trim().parse::<u16>().map_err(|_| format!("bad bounds in l.{idx}"))).collect::<Result<_, _>>()?;
        if bvals.len() != 4 { return Err(format!("l.{idx}.bounds must have 4 integers")); }
        layers.push(TemplateLayer {
            name: unescape_val(req("name")?),
            kind: LayerKind::parse(req("kind")?).ok_or_else(|| format!("bad l.{idx}.kind"))?,
            binding: LayerBinding::parse(req("binding")?).ok_or_else(|| format!("bad l.{idx}.binding"))?,
            action: LayerAction::parse(map.get("action").map(String::as_str).unwrap_or("none")).ok_or_else(|| format!("bad l.{idx}.action"))?,
            bounds: [bvals[0], bvals[1], bvals[2], bvals[3]],
            text: map.get("text").map(|s| unescape_val(s)).unwrap_or_default(),
        });
    }
    let t = CustomTemplate { schema_version, id, name, sizes, layers };
    validate_template(&t)?;
    Ok(t)
}

pub fn default_dot_clock_template() -> CustomTemplate {
    CustomTemplate {
        schema_version: TEMPLATE_SCHEMA_VERSION,
        id: "dot-clock".into(),
        name: "Dot Clock".into(),
        sizes: vec![(1, 1), (2, 1), (2, 2)],
        layers: vec![
            TemplateLayer {
                name: "clock".into(), kind: LayerKind::DotClock, binding: LayerBinding::TimeHm,
                action: LayerAction::OpenCalendar, bounds: [80, 120, 840, 520], text: String::new(),
            },
            TemplateLayer {
                name: "track".into(), kind: LayerKind::Text, binding: LayerBinding::TrackTitle,
                action: LayerAction::MediaPlayPause, bounds: [80, 680, 840, 220], text: String::new(),
            },
        ],
    }
}

pub fn templates_dir(d: &Path) -> PathBuf { d.join(TEMPLATES_DIR) }

pub fn save_template_in(d: &Path, t: &CustomTemplate) -> io::Result<()> {
    validate_template(t).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_atomic_bytes(&templates_dir(d).join(format!("{}.txt", t.id.trim())), format_template(t).as_bytes())
}

pub fn load_template_in(d: &Path, id: &str) -> io::Result<CustomTemplate> {
    if !is_safe_id(id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe template id")); }
    let text = std::fs::read_to_string(templates_dir(d).join(format!("{id}.txt")))?;
    parse_template(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn list_templates_in(d: &Path) -> Vec<CustomTemplate> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(templates_dir(d)) else { return out; };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("txt") { continue; }
        if let Ok(text) = std::fs::read_to_string(&p) {
            if let Ok(t) = parse_template(&text) { out.push(t); }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn delete_template_in(d: &Path, id: &str) -> io::Result<()> {
    if !is_safe_id(id) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsafe template id")); }
    match std::fs::remove_file(templates_dir(d).join(format!("{id}.txt"))) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn save_template(t: &CustomTemplate) -> io::Result<()> {
    save_template_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, t)
}
pub fn load_template(id: &str) -> io::Result<CustomTemplate> {
    load_template_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id)
}
pub fn list_templates() -> Vec<CustomTemplate> { super::dir().map(|d| list_templates_in(&d)).unwrap_or_default() }
pub fn delete_template(id: &str) -> io::Result<()> {
    delete_template_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luna::schema_widget::{Anchor, WidgetInstance};

    #[test]
    fn b13_limits_oob_error_names_roundtrip_and_independent_instances() {
        let mut tpl = default_dot_clock_template();
        assert!(validate_template(&tpl).is_ok());

        let d = std::env::temp_dir().join(format!("winrust-luna-builder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        save_template_in(&d, &tpl).unwrap();
        assert_eq!(load_template_in(&d, "dot-clock").unwrap(), tpl);
        assert_eq!(list_templates_in(&d).len(), 1);

        // Two independent Custom widget instances referencing same template keep separate ids/positions.
        let mut a = WidgetInstance::new("custom-1", WidgetKind::Custom, Anchor::Left, 0, 0, 1, 1);
        a.content_id = tpl.id.clone();
        let mut b = WidgetInstance::new("custom-2", WidgetKind::Custom, Anchor::Left, 1, 0, 2, 1);
        b.content_id = tpl.id.clone();
        assert_ne!(a.id, b.id);
        assert!(!a.overlaps(&b));
        b.title = "Second".into();
        assert_ne!(a.title, b.title);

        // Out-of-bounds layer reports offending layer name.
        tpl.layers[1].bounds = [900, 100, 200, 100];
        let err = validate_template(&tpl).unwrap_err();
        assert!(err.contains("track"), "expected layer name in error, got: {err}");

        // Unsafe ID rejected.
        let mut bad_id = default_dot_clock_template();
        bad_id.id = "../evil".into();
        assert!(validate_template(&bad_id).is_err());

        // >32 layers rejected.
        let mut many = default_dot_clock_template();
        many.layers = (0..33).map(|i| TemplateLayer {
            name: format!("l{i}"), kind: LayerKind::Shape, binding: LayerBinding::StaticText,
            action: LayerAction::None, bounds: [0, 0, 100, 100], text: String::new(),
        }).collect();
        assert!(validate_template(&many).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
