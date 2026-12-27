//! Background audio-reactive visual scenes host (`C10`) with 11 procedural GDI+ scenes.
use std::path::Path;
use winrust_common::luna::scenes::{self, SceneConfig};

pub(crate) mod draw;
pub(crate) mod draw_extra;
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) mod export;
mod host;

#[allow(unused_imports)]
pub(crate) use draw::{SceneColors, resolve_colors};
#[allow(unused_imports)]
pub(crate) use draw_extra::render_scene_frame;
#[allow(unused_imports)]
pub(crate) use export::save_scene_png;
#[allow(unused_imports)]
pub(crate) use host::{
    on_destroy, on_scene_reload, reposition, should_run_live, sync,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneRuntimeConfig {
    pub base: SceneConfig,
    pub audio_reactive: bool,
    pub fps_limit: u8,
    pub sensitivity_pct: u16,
}

impl Default for SceneRuntimeConfig {
    fn default() -> Self {
        Self {
            base: SceneConfig::default(),
            audio_reactive: true,
            fps_limit: 30,
            sensitivity_pct: 100,
        }
    }
}

pub(crate) fn parse_runtime_config(text: &str) -> SceneRuntimeConfig {
    let mut cfg = SceneRuntimeConfig {
        base: scenes::parse_scene(text),
        ..SceneRuntimeConfig::default()
    };
    for raw in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let Some((k, v)) = raw.trim().split_once('=') else { continue };
        match k.trim() {
            "audio_reactive" => cfg.audio_reactive = matches!(v.trim(), "1" | "true" | "yes" | "on"),
            "fps_limit" => {
                if let Ok(n) = v.trim().parse::<u8>() {
                    cfg.fps_limit = match n {
                        0..=22 => 15,
                        23..=45 => 30,
                        _ => 60,
                    };
                }
            }
            "sensitivity_pct" => {
                if let Ok(n) = v.trim().parse::<u16>() {
                    cfg.sensitivity_pct = n.clamp(50, 200);
                }
            }
            _ => {}
        }
    }
    cfg
}

pub(crate) fn load_runtime_config() -> SceneRuntimeConfig {
    let Some(dir) = winrust_common::luna::dir() else {
        return SceneRuntimeConfig::default();
    };
    let path = dir.join(scenes::SCENE_FILE);
    std::fs::read_to_string(path)
        .map(|t| parse_runtime_config(&t))
        .unwrap_or_default()
}

pub(crate) fn frame_interval_ms(fps_limit: u8) -> u32 {
    match fps_limit {
        0..=15 => 67,
        16..=30 => 33,
        _ => 16,
    }
}

#[allow(dead_code)]
pub(crate) fn export_current_png(path: &Path) -> Result<(), String> {
    save_scene_png(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_extra_scene_keys_written_by_settings() {
        let txt = "scene_id=3\ntarget=background\ncolor_mode=dual\nintensity_pct=85\naudio_reactive=0\nfps_limit=60\nsensitivity_pct=150\n";
        let cfg = parse_runtime_config(txt);
        assert_eq!(cfg.base.scene_id as u8, 3);
        assert_eq!(cfg.base.intensity_pct, 85);
        assert!(!cfg.audio_reactive);
        assert_eq!(cfg.fps_limit, 60);
        assert_eq!(cfg.sensitivity_pct, 150);

        let def = parse_runtime_config("scene_id=1\n");
        assert!(def.audio_reactive);
        assert_eq!(def.fps_limit, 30);
        assert_eq!(def.sensitivity_pct, 100);
    }
}
