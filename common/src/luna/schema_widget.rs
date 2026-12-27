//! Widget instance schema types, allowed sizes, safe ID checks, and serialization helpers.
use std::fmt;

pub const LEFT_COLS: u8 = 3;
pub const RIGHT_COLS: u8 = 2;
pub const GRID_ROWS: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetKind {
    Photo,
    Notes,
    CpuMemory,
    Timer,
    Lyrics,
    Month,
    Forecast,
    NowPlaying,
    Clock,
    AnalogClock,
    RecordPlayer,
    Cover,
    Spectrum,
    Custom,
    Event,
    Devices,
}

impl WidgetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Notes => "notes",
            Self::CpuMemory => "cpu_memory",
            Self::Timer => "timer",
            Self::Lyrics => "lyrics",
            Self::Month => "month",
            Self::Forecast => "forecast",
            Self::NowPlaying => "now_playing",
            Self::Clock => "clock",
            Self::AnalogClock => "analog_clock",
            Self::RecordPlayer => "record_player",
            Self::Cover => "cover",
            Self::Spectrum => "spectrum",
            Self::Custom => "custom",
            Self::Event => "event",
            Self::Devices => "devices",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "photo" => Some(Self::Photo),
            "notes" => Some(Self::Notes),
            "cpu_memory" => Some(Self::CpuMemory),
            "timer" => Some(Self::Timer),
            "lyrics" => Some(Self::Lyrics),
            "month" => Some(Self::Month),
            "forecast" => Some(Self::Forecast),
            "now_playing" => Some(Self::NowPlaying),
            "clock" => Some(Self::Clock),
            "analog_clock" => Some(Self::AnalogClock),
            "record_player" => Some(Self::RecordPlayer),
            "cover" => Some(Self::Cover),
            "spectrum" => Some(Self::Spectrum),
            "custom" => Some(Self::Custom),
            "event" => Some(Self::Event),
            "devices" => Some(Self::Devices),
            _ => None,
        }
    }

    pub fn allowed_sizes(&self) -> &'static [(u8, u8)] {
        match self {
            Self::Photo => &[(1, 1), (2, 1), (2, 2)],
            Self::Notes => &[(2, 1), (2, 2)],
            Self::CpuMemory => &[(1, 1), (2, 1)],
            Self::Timer => &[(1, 1), (2, 1)],
            Self::Lyrics => &[(2, 1), (2, 2)],
            Self::Month => &[(2, 2)],
            Self::Forecast => &[(1, 1), (2, 1), (2, 2)],
            Self::NowPlaying => &[(2, 1), (2, 2)],
            Self::Clock => &[(1, 1), (2, 1)],
            Self::AnalogClock => &[(1, 1), (2, 2)],
            Self::RecordPlayer => &[(2, 2)],
            Self::Cover => &[(1, 1), (2, 2)],
            Self::Spectrum => &[(1, 1), (2, 1), (2, 2)],
            Self::Custom => &[(1, 1), (2, 1), (2, 2)],
            Self::Event => &[(1, 1), (2, 1)],
            Self::Devices => &[(1, 1), (2, 1)],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Right,
}

impl Anchor {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn max_cols(&self) -> u8 {
        match self {
            Self::Left => LEFT_COLS,
            Self::Right => RIGHT_COLS,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidgetInstance {
    pub id: String,
    pub kind: WidgetKind,
    pub anchor: Anchor,
    pub col: u8,
    pub row: u8,
    pub w: u8,
    pub h: u8,
    pub visible: bool,
    pub content_id: String,
    pub asset_id: String,
    pub crop_x: u8,
    pub crop_y: u8,
    pub zoom: u16,
    pub title: String,
    pub pos_x_dip: Option<i32>,
    pub pos_y_dip: Option<i32>,
}

impl WidgetInstance {
    pub fn new(id: &str, kind: WidgetKind, anchor: Anchor, col: u8, row: u8, w: u8, h: u8) -> Self {
        Self {
            id: id.to_string(),
            kind,
            anchor,
            col,
            row,
            w,
            h,
            visible: true,
            content_id: String::new(),
            asset_id: String::new(),
            crop_x: 50,
            crop_y: 50,
            zoom: 100,
            title: String::new(),
            pos_x_dip: None,
            pos_y_dip: None,
        }
    }

    pub fn is_free_positioned(&self) -> bool {
        self.pos_x_dip.is_some()
    }

    pub fn fits_grid(&self) -> bool {
        self.w > 0
            && self.h > 0
            && self.col.saturating_add(self.w) <= self.anchor.max_cols()
            && self.row.saturating_add(self.h) <= GRID_ROWS
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        if self.anchor != other.anchor { return false; }
        let x0 = self.col.max(other.col);
        let y0 = self.row.max(other.row);
        let x1 = self.col.saturating_add(self.w).min(other.col.saturating_add(other.w));
        let y1 = self.row.saturating_add(self.h).min(other.row.saturating_add(other.h));
        x0 < x1 && y0 < y1
    }
}

/// Validates IDs for profile filenames, note content IDs, and widget IDs (rejects traversal/separators).
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.contains("..")
        && !id.bytes().any(|b| b < 0x20 || b == 0x7F || matches!(b, b'/' | b'\\' | b':' | b'=' | b'\t'))
}

pub fn escape_val(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '=' => out.push_str("\\e"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn unescape_val(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('e') => out.push('='),
                Some('\\') => out.push('\\'),
                Some(other) => { out.push('\\'); out.push(other); }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub(super) fn validate_widget(w: &WidgetInstance) -> Result<(), String> {
    if !is_safe_id(&w.id) { return Err(format!("invalid widget id: {}", w.id)); }
    if !w.kind.allowed_sizes().contains(&(w.w, w.h)) {
        return Err(format!("disallowed size {}x{} for {}", w.w, w.h, w.kind.as_str()));
    }
    if !w.fits_grid() {
        return Err(format!("widget {} out of bounds", w.id));
    }
    if !w.content_id.is_empty() && !is_safe_id(&w.content_id) {
        return Err(format!("unsafe content_id in {}", w.id));
    }
    if !w.asset_id.is_empty() && !super::assets::is_safe_asset_id(&w.asset_id) {
        return Err(format!("unsafe asset_id in {}", w.id));
    }
    if w.crop_x > 100 || w.crop_y > 100 || !(100..=300).contains(&w.zoom) {
        return Err(format!("invalid crop/zoom in {}", w.id));
    }
    if let Some(x) = w.pos_x_dip {
        if !(-16384..=16384).contains(&x) { return Err(format!("pos_x_dip out of range in {}", w.id)); }
    }
    if let Some(y) = w.pos_y_dip {
        if !(-16384..=16384).contains(&y) { return Err(format!("pos_y_dip out of range in {}", w.id)); }
    }
    Ok(())
}

pub fn validate_no_overlap(widgets: &[WidgetInstance]) -> Result<(), String> {
    for i in 0..widgets.len() {
        if !widgets[i].visible { continue; }
        for j in (i + 1)..widgets.len() {
            if !widgets[j].visible { continue; }
            if widgets[i].is_free_positioned() || widgets[j].is_free_positioned() { continue; }
            if widgets[i].overlaps(&widgets[j]) {
                return Err(format!("overlapping widgets: {} and {}", widgets[i].id, widgets[j].id));
            }
        }
    }
    Ok(())
}

impl fmt::Display for WidgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
}

pub(super) fn fmt_widget(out: &mut String, idx: usize, w: &WidgetInstance) {
    out.push_str(&format!(
        "w.{idx}.id={}\nw.{idx}.kind={}\nw.{idx}.anchor={}\nw.{idx}.col={}\nw.{idx}.row={}\nw.{idx}.w={}\nw.{idx}.h={}\nw.{idx}.visible={}\n",
        w.id, w.kind.as_str(), w.anchor.as_str(), w.col, w.row, w.w, w.h, u8::from(w.visible),
    ));
    if !w.content_id.is_empty() { out.push_str(&format!("w.{idx}.content_id={}\n", w.content_id)); }
    if !w.asset_id.is_empty() { out.push_str(&format!("w.{idx}.asset_id={}\n", w.asset_id)); }
    if w.crop_x != 50 { out.push_str(&format!("w.{idx}.crop_x={}\n", w.crop_x)); }
    if w.crop_y != 50 { out.push_str(&format!("w.{idx}.crop_y={}\n", w.crop_y)); }
    if w.zoom != 100 { out.push_str(&format!("w.{idx}.zoom={}\n", w.zoom)); }
    if !w.title.is_empty() { out.push_str(&format!("w.{idx}.title={}\n", escape_val(&w.title))); }
    if let Some(x) = w.pos_x_dip { out.push_str(&format!("w.{idx}.x={x}\n")); }
    if let Some(y) = w.pos_y_dip { out.push_str(&format!("w.{idx}.y={y}\n")); }
}
