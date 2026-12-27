//! Audio-reactive scene configuration (11 scenes) persisted in `%APPDATA%\WinRust\luna\scene.txt` (C10).
use std::{io, path::Path};

use crate::style::write_atomic_bytes;

pub const SCENE_FILE: &str = "scene.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SceneId {
    Loop = 1,
    Bars = 2,
    Halo = 3,
    Aurora = 4,
    Terrain = 5,
    WaveLine = 6,
    Vinyl = 7,
    Constellation = 8,
    Contours = 9,
    Matrix = 10,
    LyricLine = 11,
}

impl SceneId {
    pub const ALL: [SceneId; 11] = [
        Self::Loop, Self::Bars, Self::Halo, Self::Aurora, Self::Terrain,
        Self::WaveLine, Self::Vinyl, Self::Constellation, Self::Contours,
        Self::Matrix, Self::LyricLine,
    ];

    pub fn as_u8(self) -> u8 { self as u8 }

    pub fn from_u8(n: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&s| s.as_u8() == n)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loop => "loop", Self::Bars => "bars", Self::Halo => "halo", Self::Aurora => "aurora",
            Self::Terrain => "terrain", Self::WaveLine => "wave_line", Self::Vinyl => "vinyl",
            Self::Constellation => "constellation", Self::Contours => "contours",
            Self::Matrix => "matrix", Self::LyricLine => "lyric_line",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let t = s.trim();
        if let Ok(n) = t.parse::<u8>() { return Self::from_u8(n); }
        Self::ALL.into_iter().find(|&id| id.as_str() == t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneTarget {
    Off,
    Background,
    WidgetOnly,
}

impl SceneTarget {
    pub fn as_str(self) -> &'static str {
        match self { Self::Off => "off", Self::Background => "background", Self::WidgetOnly => "widget_only" }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "off" => Some(Self::Off), "background" => Some(Self::Background), "widget_only" => Some(Self::WidgetOnly), _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneColorMode {
    Accent,
    Album,
    Dual,
}

impl SceneColorMode {
    pub fn as_str(self) -> &'static str {
        match self { Self::Accent => "accent", Self::Album => "album", Self::Dual => "dual" }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "accent" => Some(Self::Accent), "album" => Some(Self::Album), "dual" => Some(Self::Dual), _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneConfig {
    pub scene_id: SceneId,
    pub target: SceneTarget,
    pub color_mode: SceneColorMode,
    pub intensity_pct: u8,
}

impl Default for SceneConfig {
    fn default() -> Self {
        Self { scene_id: SceneId::Loop, target: SceneTarget::Background, color_mode: SceneColorMode::Accent, intensity_pct: 70 }
    }
}

pub fn format_scene(cfg: &SceneConfig) -> String {
    format!(
        "scene_id={}\ntarget={}\ncolor_mode={}\nintensity_pct={}\n",
        cfg.scene_id.as_u8(), cfg.target.as_str(), cfg.color_mode.as_str(), cfg.intensity_pct.min(100),
    )
}

pub fn parse_scene(text: &str) -> SceneConfig {
    let mut cfg = SceneConfig::default();
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        match k.trim() {
            "scene_id" => if let Some(id) = SceneId::parse(v) { cfg.scene_id = id; },
            "target" => if let Some(t) = SceneTarget::parse(v) { cfg.target = t; },
            "color_mode" => if let Some(m) = SceneColorMode::parse(v) { cfg.color_mode = m; },
            "intensity_pct" => if let Ok(n) = v.trim().parse::<u8>() { cfg.intensity_pct = n.min(100); },
            _ => {}
        }
    }
    cfg
}

pub fn load_scene_in(d: &Path) -> SceneConfig {
    std::fs::read_to_string(d.join(SCENE_FILE)).map(|t| parse_scene(&t)).unwrap_or_default()
}

pub fn save_scene_in(d: &Path, cfg: &SceneConfig) -> io::Result<()> {
    write_atomic_bytes(&d.join(SCENE_FILE), format_scene(cfg).as_bytes())
}

pub fn reset_scene_in(d: &Path) -> io::Result<SceneConfig> {
    let def = SceneConfig::default();
    save_scene_in(d, &def)?;
    Ok(def)
}

pub fn load_scene() -> SceneConfig { super::dir().map(|d| load_scene_in(&d)).unwrap_or_default() }

pub fn save_scene(cfg: &SceneConfig) -> io::Result<()> {
    save_scene_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?, cfg)
}

pub fn reset_scene() -> io::Result<SceneConfig> {
    reset_scene_in(&super::dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_roundtrip_all_11_and_reset() {
        for (i, &id) in SceneId::ALL.iter().enumerate() {
            assert_eq!(id.as_u8() as usize, i + 1);
            assert_eq!(SceneId::from_u8(id.as_u8()), Some(id));
            assert_eq!(SceneId::parse(id.as_str()), Some(id));
        }
        let d = std::env::temp_dir().join(format!("winrust-luna-scene-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let cfg = SceneConfig { scene_id: SceneId::Contours, target: SceneTarget::WidgetOnly, color_mode: SceneColorMode::Dual, intensity_pct: 95 };
        save_scene_in(&d, &cfg).unwrap();
        assert_eq!(load_scene_in(&d), cfg);
        assert_eq!(reset_scene_in(&d).unwrap(), SceneConfig::default());
        assert_eq!(load_scene_in(&d), SceneConfig::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
