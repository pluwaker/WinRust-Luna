//! Free DIP widget positioning and smart alignment/spacing guides.

pub const SNAP_THRESHOLD_DIP: i32 = 8;
pub const GAP_DIP: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapGuide {
    pub vertical: bool,
    pub coord_dip: i32,
    pub start_dip: i32,
    pub end_dip: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapResult {
    pub x_dip: i32,
    pub y_dip: i32,
    pub guides: Vec<SnapGuide>,
}

struct AxisCand {
    delta: i32,
    coord: i32,
    span_lo: i32,
    span_hi: i32,
}

fn try_snap_axis(
    base: i32,
    max_pos: i32,
    mon_len: i32,
    other_lo: i32,
    other_hi: i32,
    targets: &[(i32, i32, i32, i32)], // (target_coord, anchor_offset, span_lo, span_hi)
) -> Option<(i32, SnapGuide)> {
    let mut best: Option<AxisCand> = None;
    for &(target, offset, slo, shi) in targets {
        let delta = target - (base + offset);
        if delta.abs() > SNAP_THRESHOLD_DIP { continue; }
        let snapped = base + delta;
        if snapped < 0 || snapped > max_pos { continue; }
        let replace = match &best {
            None => true,
            Some(prev) => delta.abs() < prev.delta.abs(),
        };
        if replace {
            let lo = slo.min(other_lo).clamp(0, mon_len);
            let hi = shi.max(other_hi).clamp(lo, mon_len);
            best = Some(AxisCand { delta, coord: target, span_lo: lo, span_hi: hi });
        }
    }
    best.map(|c| {
        let pos = (base + c.delta).clamp(0, max_pos);
        (pos, SnapGuide { vertical: false, coord_dip: c.coord, start_dip: c.span_lo, end_dip: c.span_hi })
    })
}

fn collect_axis_targets(
    size: i32,
    mon_len: i32,
    cross_len: i32,
    others: &[[i32; 4]],
    horizontal: bool,
) -> Vec<(i32, i32, i32, i32)> {
    let half = size / 2;
    let mut t = Vec::with_capacity(9 + others.len() * 11);
    // Monitor edges and center.
    for coord in [0, mon_len / 2, mon_len] {
        for off in [0, half, size] {
            t.push((coord, off, 0, cross_len));
        }
    }
    for &[ox, oy, ow, oh] in others {
        if ow <= 0 || oh <= 0 { continue; }
        let (o0, osz, c0, csz) = if horizontal { (ox, ow, oy, oh) } else { (oy, oh, ox, ow) };
        let o1 = o0 + osz;
        let oc = o0 + osz / 2;
        let c1 = c0 + csz;
        for coord in [o0, oc, o1] {
            for off in [0, half, size] {
                t.push((coord, off, c0, c1));
            }
        }
        // 16-DIP spacing guides between dragged rect and sibling.
        t.push((o0 - GAP_DIP, size, c0, c1));
        t.push((o1 + GAP_DIP, 0, c0, c1));
    }
    t
}

/// Clamps `[raw_x, raw_y, w, h]` inside `[0..mon_w, 0..mon_h]` and, when `enabled`,
/// snaps edges, centers, and 16-DIP gaps to visible siblings and monitor bounds.
pub fn snap_widget(
    raw_x: i32,
    raw_y: i32,
    w: i32,
    h: i32,
    mon_w: i32,
    mon_h: i32,
    others: &[[i32; 4]],
    enabled: bool,
) -> SnapResult {
    let mw = mon_w.max(0);
    let mh = mon_h.max(0);
    let cw = w.clamp(0, mw);
    let ch = h.clamp(0, mh);
    let max_x = (mw - cw).max(0);
    let max_y = (mh - ch).max(0);
    let base_x = raw_x.clamp(0, max_x);
    let base_y = raw_y.clamp(0, max_y);
    if !enabled {
        return SnapResult { x_dip: base_x, y_dip: base_y, guides: Vec::new() };
    }
    let x_targets = collect_axis_targets(cw, mw, mh, others, true);
    let y_targets = collect_axis_targets(ch, mh, mw, others, false);
    let mut guides = Vec::with_capacity(2);
    let x = match try_snap_axis(base_x, max_x, mh, base_y, base_y + ch, &x_targets) {
        Some((sx, mut g)) => { g.vertical = true; guides.push(g); sx }
        None => base_x,
    };
    let y = match try_snap_axis(base_y, max_y, mw, x, x + cw, &y_targets) {
        Some((sy, mut g)) => { g.vertical = false; guides.push(g); sy }
        None => base_y,
    };
    // Re-fit vertical guide cross span to snapped `y`.
    if let Some(vg) = guides.iter_mut().find(|g| g.vertical) {
        vg.start_dip = vg.start_dip.min(y).clamp(0, mh);
        vg.end_dip = vg.end_dip.max(y + ch).clamp(vg.start_dip, mh);
    }
    SnapResult { x_dip: x, y_dip: y, guides }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_disabled_and_monitor_center_snap() {
        let off = snap_widget(-50, 2000, 200, 100, 1920, 1080, &[], false);
        assert_eq!((off.x_dip, off.y_dip, off.guides.len()), (0, 980, 0));

        // Near monitor center: center_x = 960, w = 200 -> x = 860. raw = 865 (delta -5).
        let center = snap_widget(865, 50, 200, 100, 1920, 1080, &[], true);
        assert_eq!(center.x_dip, 860);
        assert!(center.guides.iter().any(|g| g.vertical && g.coord_dip == 960));

        // Far from any snap line stays untouched.
        let free = snap_widget(300, 300, 150, 150, 1920, 1080, &[], true);
        assert_eq!((free.x_dip, free.y_dip, free.guides.len()), (300, 300, 0));
    }

    #[test]
    fn sibling_edge_center_and_gap_16_snap() {
        let sib = [[100, 200, 200, 160]];
        // Left edge align: raw_x = 105 -> snaps to 100.
        let edge = snap_widget(105, 500, 180, 120, 1920, 1080, &sib, true);
        assert_eq!(edge.x_dip, 100);
        assert!(edge.guides.iter().any(|g| g.vertical && g.coord_dip == 100));

        // 16-DIP gap to right of sibling: 100 + 200 + 16 = 316. raw_x = 321 (delta -5).
        let gap = snap_widget(321, 203, 180, 160, 1920, 1080, &sib, true);
        assert_eq!((gap.x_dip, gap.y_dip), (316, 200));
        assert_eq!(gap.guides.len(), 2);

        // 16-DIP gap above sibling: sib top 200, dragged h 100 -> y = 84. raw_y = 79.
        let gap_top = snap_widget(100, 79, 200, 100, 1920, 1080, &sib, true);
        assert_eq!(gap_top.y_dip, 84);
        assert!(gap_top.guides.iter().any(|g| !g.vertical && g.coord_dip == 184));

        // Sibling center align: sib center x = 200, dragged w = 100 -> x = 150. raw_x = 156.
        let ctr = snap_widget(156, 500, 100, 100, 1920, 1080, &sib, true);
        assert_eq!(ctr.x_dip, 150);
    }

    #[test]
    fn outside_threshold_does_not_snap_and_clamps_oversized() {
        let sib = [[100, 100, 100, 100]];
        let res = snap_widget(109, 109, 100, 100, 1920, 1080, &sib, true);
        assert_eq!((res.x_dip, res.y_dip, res.guides.len()), (109, 109, 0));

        let big = snap_widget(50, 50, 3000, 2000, 1920, 1080, &[], true);
        assert_eq!((big.x_dip, big.y_dip), (0, 0));
    }

    #[test]
    fn free_pos_schema_layout_overlap_and_editor_stack_sync() {
        use crate::luna::{
            format_profile, parse_profile, validate_no_overlap,
            grid::{DraftEditor, MoveOutcome},
            layout::widget_rect_dip,
            presets::preset_widgets,
            schema::{Profile, SCHEMA_VERSION},
            schema_widget::{Anchor, WidgetInstance, WidgetKind},
            stacks::validate_no_overlap_with_stacks,
        };
        let mut a = WidgetInstance::new("a", WidgetKind::Photo, Anchor::Left, 0, 0, 1, 1);
        let b = WidgetInstance::new("b", WidgetKind::Photo, Anchor::Left, 0, 0, 1, 1);
        assert!(validate_no_overlap(&[a.clone(), b.clone()]).is_err());

        a.pos_x_dip = Some(500);
        a.pos_y_dip = Some(300);
        assert_eq!(widget_rect_dip(1920, 1080, &a), [500, 300, 164, 164]);
        a.pos_x_dip = Some(5000);
        a.pos_y_dip = Some(-20);
        assert_eq!(widget_rect_dip(1920, 1080, &a), [1920 - 164, 0, 164, 164]);
        assert!(validate_no_overlap(&[a.clone(), b.clone()]).is_ok());
        assert!(validate_no_overlap_with_stacks(&[a.clone(), b.clone()], &[]).is_ok());

        let p = Profile {
            schema_version: SCHEMA_VERSION, enabled: true, profile_id: "luna05".into(),
            widgets: vec![a.clone(), b], ..Profile::default()
        };
        let txt = format_profile(&p);
        assert!(txt.contains("w.0.x=5000") && txt.contains("w.0.y=-20") && !txt.contains("w.1.x="));
        assert_eq!(parse_profile(&txt).unwrap(), p);
        assert!(parse_profile(&txt.replace("w.0.x=5000", "w.0.x=20000")).is_err());

        // Stack siblings move together on move_free, and undo restores both.
        let mut p2 = Profile { enabled: true, widgets: preset_widgets("luna05"), ..Profile::default() };
        p2.widgets.retain(|w| matches!(w.id.as_str(), "crown" | "wings"));
        let mut ed = DraftEditor::enter(&p2);
        ed.stack_widgets("wings", "crown").unwrap();
        assert_eq!(ed.move_free("crown", 420, 260), MoveOutcome::Moved);
        for w in &ed.profile().widgets {
            assert_eq!((w.pos_x_dip, w.pos_y_dip), (Some(420), Some(260)));
        }
        assert_eq!(ed.nudge_free("crown", 2000, -500, 1920, 1080), MoveOutcome::Moved);
        assert_eq!(ed.profile().widgets[0].pos_x_dip, Some(1920 - 164));
        assert_eq!(ed.profile().widgets[0].pos_y_dip, Some(0));
        assert_eq!(ed.move_free("crown", 20_000, 0), MoveOutcome::Blocked);
        assert!(ed.undo());
        assert_eq!(ed.profile().widgets[0].pos_x_dip, Some(420));
    }
}
