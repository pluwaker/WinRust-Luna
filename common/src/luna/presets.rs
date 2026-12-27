//! Built-in Luna 05 and Aurora presets plus non-destructive compact layout mapping.
use super::schema_widget::{Anchor, WidgetInstance, WidgetKind};

pub const LUNA05_ACCENT: u32 = 0xFFBF39;
pub const AURORA_ACCENT: u32 = 0x8BE6D3;
pub const PULSE_ACCENT: u32 = 0xFF625D;

pub fn preset_accent(profile_id: &str) -> u32 {
    match profile_id.trim() {
        "aurora" => AURORA_ACCENT,
        "pulse" => PULSE_ACCENT,
        _ => LUNA05_ACCENT,
    }
}

/// Returns the preset widget list for `"luna05"` (11), `"aurora"` (5), or `"pulse"` (3).
pub fn preset_widgets(profile_id: &str) -> Vec<WidgetInstance> {
    match profile_id.trim() {
        "aurora" => aurora_widgets(),
        "pulse" => pulse_widgets(),
        _ => luna05_widgets(),
    }
}

fn luna05_widgets() -> Vec<WidgetInstance> {
    let mut notes = WidgetInstance::new("notes", WidgetKind::Notes, Anchor::Left, 0, 3, 2, 2);
    notes.content_id = "notes-main".into();
    let mut timer = WidgetInstance::new("timer", WidgetKind::Timer, Anchor::Left, 2, 4, 1, 1);
    timer.content_id = "timer-main".into();
    vec![
        WidgetInstance::new("angel", WidgetKind::Photo, Anchor::Left, 0, 0, 2, 2),
        WidgetInstance::new("crown", WidgetKind::Photo, Anchor::Left, 2, 0, 1, 1),
        WidgetInstance::new("wings", WidgetKind::Photo, Anchor::Left, 2, 1, 1, 1),
        WidgetInstance::new("beard", WidgetKind::Photo, Anchor::Left, 0, 2, 2, 1),
        WidgetInstance::new("back", WidgetKind::Photo, Anchor::Left, 2, 2, 1, 1),
        notes,
        WidgetInstance::new("resources", WidgetKind::CpuMemory, Anchor::Left, 2, 3, 1, 1),
        timer,
        WidgetInstance::new("lyrics", WidgetKind::Lyrics, Anchor::Right, 0, 0, 2, 1),
        WidgetInstance::new("calendar", WidgetKind::Month, Anchor::Right, 0, 1, 2, 2),
        WidgetInstance::new("weather", WidgetKind::Forecast, Anchor::Right, 0, 3, 2, 2),
    ]
}

fn aurora_widgets() -> Vec<WidgetInstance> {
    vec![
        WidgetInstance::new("weather", WidgetKind::Forecast, Anchor::Left, 0, 0, 1, 1),
        WidgetInstance::new("clock", WidgetKind::Clock, Anchor::Left, 1, 0, 1, 1),
        WidgetInstance::new("track", WidgetKind::NowPlaying, Anchor::Left, 0, 1, 2, 1),
        WidgetInstance::new("watch", WidgetKind::AnalogClock, Anchor::Right, 1, 0, 1, 1),
        WidgetInstance::new("disc", WidgetKind::RecordPlayer, Anchor::Right, 0, 1, 2, 2),
    ]
}

fn pulse_widgets() -> Vec<WidgetInstance> {
    let mut focus = WidgetInstance::new("focus", WidgetKind::Timer, Anchor::Left, 1, 0, 1, 1);
    focus.content_id = "timer-focus".into();
    vec![
        WidgetInstance::new("cover", WidgetKind::Cover, Anchor::Left, 0, 0, 1, 1),
        focus,
        WidgetInstance::new("player", WidgetKind::NowPlaying, Anchor::Left, 0, 1, 2, 1),
    ]
}

/// Computes the 4-row 128 DIP compact projection (`luna05-compact.json`) without mutating stored layout.
/// `angel` and `notes` alternate inside the shared `(Left, 0, 0, 2, 2)` slot based on `active_page % 2`.
pub fn compact_layout(widgets: &[WidgetInstance], active_page: u8) -> Vec<WidgetInstance> {
    let show_notes = active_page % 2 == 1;
    let mut out = Vec::with_capacity(widgets.len());
    for w in widgets {
        let mut c = w.clone();
        match c.id.as_str() {
            "angel" => { c.anchor = Anchor::Left; c.col = 0; c.row = 0; c.w = 2; c.h = 2; c.visible = w.visible && !show_notes; }
            "notes" => { c.anchor = Anchor::Left; c.col = 0; c.row = 0; c.w = 2; c.h = 2; c.visible = w.visible && show_notes; }
            "timer" => { c.anchor = Anchor::Left; c.col = 2; c.row = 0; c.w = 1; c.h = 1; }
            "resources" => { c.anchor = Anchor::Left; c.col = 2; c.row = 1; c.w = 1; c.h = 1; }
            "beard" => { c.anchor = Anchor::Left; c.col = 0; c.row = 2; c.w = 2; c.h = 1; }
            "crown" => { c.anchor = Anchor::Left; c.col = 2; c.row = 2; c.w = 1; c.h = 1; }
            "wings" => { c.anchor = Anchor::Left; c.col = 0; c.row = 3; c.w = 1; c.h = 1; }
            "back" => { c.anchor = Anchor::Left; c.col = 1; c.row = 3; c.w = 1; c.h = 1; }
            "lyrics" => { c.anchor = Anchor::Right; c.col = 0; c.row = 0; c.w = 2; c.h = 1; }
            "calendar" => { c.anchor = Anchor::Right; c.col = 0; c.row = 1; c.w = 2; c.h = 2; }
            "weather" if c.anchor == Anchor::Right => { c.col = 0; c.row = 3; c.w = 2; c.h = 1; }
            _ if c.row >= 4 => { c.visible = false; }
            _ => {}
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_counts_and_accents_match_design_refs() {
        assert_eq!(preset_widgets("luna05").len(), 11);
        assert_eq!(preset_accent("luna05"), 0xFFBF39);
        assert_eq!(preset_widgets("aurora").len(), 5);
        assert_eq!(preset_accent("aurora"), 0x8BE6D3);
        let pulse = preset_widgets("pulse");
        assert_eq!(pulse.len(), 3);
        assert_eq!(preset_accent("pulse"), 0xFF625D);
        assert_eq!((pulse[0].id.as_str(), pulse[0].kind, pulse[0].col, pulse[0].row), ("cover", WidgetKind::Cover, 0, 0));
        assert_eq!((pulse[1].id.as_str(), pulse[1].kind, pulse[1].content_id.as_str()), ("focus", WidgetKind::Timer, "timer-focus"));
        assert_eq!((pulse[2].id.as_str(), pulse[2].kind, pulse[2].w, pulse[2].h), ("player", WidgetKind::NowPlaying, 2, 1));
    }

    #[test]
    fn compact_layout_pages_angel_and_notes_without_mutating_source() {
        let base = preset_widgets("luna05");
        let p0 = compact_layout(&base, 0);
        let p1 = compact_layout(&base, 1);
        fn find<'a>(list: &'a [WidgetInstance], id: &str) -> &'a WidgetInstance { list.iter().find(|w| w.id == id).unwrap() }
        assert!(find(&p0, "angel").visible && !find(&p0, "notes").visible);
        assert!(!find(&p1, "angel").visible && find(&p1, "notes").visible);
        assert_eq!(find(&p0, "timer").row, 0);
        assert_eq!(find(&p0, "weather").h, 1);
        // Stored full layout untouched.
        assert!(find(&base, "angel").visible && find(&base, "notes").visible);
        assert_eq!(find(&base, "weather").h, 2);
    }
}
