use crate::model::Output;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapDirection {
    LeftOf,
    RightOf,
    Above,
    Below,
}

pub fn snap_output(
    outputs: &mut [Output],
    target_idx: usize,
    anchor_idx: usize,
    dir: SnapDirection,
) {
    if target_idx == anchor_idx || target_idx >= outputs.len() || anchor_idx >= outputs.len() {
        return;
    }

    let anchor_x = outputs[anchor_idx].x;
    let anchor_y = outputs[anchor_idx].y;
    let (anchor_w, anchor_h) = outputs[anchor_idx].effective_logical_size();
    let (target_w, target_h) = outputs[target_idx].effective_logical_size();

    let (new_x, new_y) = match dir {
        SnapDirection::RightOf => (anchor_x + anchor_w as i32, anchor_y),
        SnapDirection::LeftOf => (anchor_x - target_w as i32, anchor_y),
        SnapDirection::Above => (anchor_x, anchor_y - target_h as i32),
        SnapDirection::Below => (anchor_x, anchor_y + anchor_h as i32),
    };

    outputs[target_idx].x = new_x;
    outputs[target_idx].y = new_y;
    normalize_origin(outputs);
}

pub fn nudge_output(outputs: &mut [Output], target_idx: usize, dx: i32, dy: i32) {
    if let Some(out) = outputs.get_mut(target_idx) {
        out.x += dx;
        out.y += dy;
    }
}

pub fn normalize_origin(outputs: &mut [Output]) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut any_enabled = false;

    for out in outputs.iter() {
        if out.enabled {
            any_enabled = true;
            min_x = min_x.min(out.x);
            min_y = min_y.min(out.y);
        }
    }

    if !any_enabled {
        return;
    }

    if min_x != 0 || min_y != 0 {
        for out in outputs.iter_mut() {
            if out.enabled {
                out.x -= min_x;
                out.y -= min_y;
            }
        }
    }
}

pub fn find_overlaps(outputs: &[Output]) -> Vec<(usize, usize)> {
    let mut overlaps = Vec::new();
    for i in 0..outputs.len() {
        if !outputs[i].enabled {
            continue;
        }
        let (wi, hi) = outputs[i].effective_logical_size();
        let x1_min = outputs[i].x;
        let y1_min = outputs[i].y;
        let x1_max = x1_min + wi as i32;
        let y1_max = y1_min + hi as i32;

        for (j, out_j) in outputs.iter().enumerate().skip(i + 1) {
            if !out_j.enabled {
                continue;
            }
            let (wj, hj) = out_j.effective_logical_size();
            let x2_min = out_j.x;
            let y2_min = out_j.y;
            let x2_max = x2_min + wj as i32;
            let y2_max = y2_min + hj as i32;

            if x1_min < x2_max && x1_max > x2_min && y1_min < y2_max && y1_max > y2_min {
                overlaps.push((i, j));
            }
        }
    }
    overlaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, Transform};

    fn make_out(name: &str, x: i32, y: i32, w: u32, h: u32) -> Output {
        Output {
            name: name.to_string(),
            make: String::new(),
            model: String::new(),
            enabled: true,
            x,
            y,
            logical_width: w,
            logical_height: h,
            scale: 1.0,
            transform: Transform::Normal,
            current_mode: Some(0),
            modes: vec![Mode {
                width: w,
                height: h,
                refresh_mhz: 60000,
                is_preferred: true,
            }],
        }
    }

    #[test]
    fn snap_left_normalizes_origin_to_zero() {
        let mut outputs = vec![
            make_out("LVDS-1", 0, 0, 1366, 768),
            make_out("HDMI-A-1", 1366, 0, 1920, 1080),
        ];

        snap_output(&mut outputs, 1, 0, SnapDirection::LeftOf);
        assert_eq!(outputs[1].x, 0);
        assert_eq!(outputs[0].x, 1920);
        assert!(find_overlaps(&outputs).is_empty());
    }

    #[test]
    fn detects_overlapping_monitors() {
        let outputs = vec![
            make_out("LVDS-1", 0, 0, 1366, 768),
            make_out("HDMI-A-1", 1000, 0, 1920, 1080),
        ];
        assert_eq!(find_overlaps(&outputs), vec![(0, 1)]);
    }
}
