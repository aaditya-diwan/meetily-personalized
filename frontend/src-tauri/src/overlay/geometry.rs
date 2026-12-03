//! Where the overlay window goes: pure placement and clamping maths.
//!
//! Everything is in physical pixels, the unit Tauri reports for window and monitor positions.

use serde::{Deserialize, Serialize};

/// A window rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The usable area of a monitor (work area, excluding the taskbar) in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Default overlay size in logical pixels (Phase 1 approved 420 × 560; enlarged in Phase 6b).
pub const DEFAULT_SIZE: (u32, u32) = (520, 680);
/// Smallest overlay size in logical pixels.
pub const MIN_SIZE: (u32, u32) = (280, 200);
/// Gap kept between the default position and the monitor edge, in logical pixels.
pub const EDGE_MARGIN: u32 = 24;

/// Decide where the overlay goes.
///
/// * `saved`: the last saved rectangle, if any.
/// * `monitors`: the monitors that exist now. `primary` indexes into it.
/// * `scale`: the primary monitor's scale factor, for the logical-pixel defaults.
///
/// A saved rectangle stays on the monitor it overlaps most, moved and shrunk so it is fully
/// visible there. If it overlaps no monitor (its monitor was unplugged), or nothing was saved,
/// the overlay goes to the top-right of the primary monitor.
pub fn place_overlay(
    saved: Option<Rect>,
    monitors: &[MonitorArea],
    primary: usize,
    scale: f64,
) -> Rect {
    let scaled = |logical: u32| (f64::from(logical) * scale).round() as u32;

    let Some(primary_area) = monitors.get(primary).or_else(|| monitors.first()).copied() else {
        // No monitor information: nothing to clamp against.
        return saved.unwrap_or(Rect {
            x: 0,
            y: 0,
            width: scaled(DEFAULT_SIZE.0),
            height: scaled(DEFAULT_SIZE.1),
        });
    };

    let min_size = (scaled(MIN_SIZE.0), scaled(MIN_SIZE.1));

    if let Some(saved) = saved {
        let best = monitors
            .iter()
            .map(|monitor| (overlap_area(saved, *monitor), *monitor))
            .filter(|(area, _)| *area > 0)
            .max_by_key(|(area, _)| *area);
        if let Some((_, monitor)) = best {
            return fit_inside(saved, monitor, min_size);
        }
    }

    // First run, or the saved monitor is gone: top-right of the primary monitor.
    let margin = scaled(EDGE_MARGIN) as i32;
    let size = saved
        .map(|r| (r.width, r.height))
        .unwrap_or((scaled(DEFAULT_SIZE.0), scaled(DEFAULT_SIZE.1)));
    let top_right = Rect {
        x: right(primary_area) - margin - size.0 as i32,
        y: primary_area.y + margin,
        width: size.0,
        height: size.1,
    };
    fit_inside(top_right, primary_area, min_size)
}

fn right(area: MonitorArea) -> i32 {
    area.x + area.width as i32
}

fn bottom(area: MonitorArea) -> i32 {
    area.y + area.height as i32
}

fn overlap_area(rect: Rect, monitor: MonitorArea) -> i64 {
    let left = rect.x.max(monitor.x);
    let top = rect.y.max(monitor.y);
    let right_edge = (rect.x + rect.width as i32).min(right(monitor));
    let bottom_edge = (rect.y + rect.height as i32).min(bottom(monitor));
    if right_edge <= left || bottom_edge <= top {
        return 0;
    }
    i64::from(right_edge - left) * i64::from(bottom_edge - top)
}

/// Shrink `rect` to fit `monitor` (but not below `min_size`, unless the monitor is smaller) and
/// move it the least distance needed to be fully inside.
fn fit_inside(rect: Rect, monitor: MonitorArea, min_size: (u32, u32)) -> Rect {
    let width = rect.width.max(min_size.0).min(monitor.width);
    let height = rect.height.max(min_size.1).min(monitor.height);
    let x = rect.x.clamp(monitor.x, right(monitor) - width as i32);
    let y = rect.y.clamp(monitor.y, bottom(monitor) - height as i32);
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: MonitorArea = MonitorArea {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    // A second monitor to the right, taller, at 150% scale.
    const RIGHT: MonitorArea = MonitorArea {
        x: 1920,
        y: -200,
        width: 2560,
        height: 1400,
    };

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn first_run_goes_top_right_of_the_primary_monitor() {
        assert_eq!(
            place_overlay(None, &[LEFT, RIGHT], 0, 1.0),
            rect(1920 - 24 - 520, 24, 520, 680)
        );
        // Defaults are logical pixels: scaled on a 150% primary monitor.
        assert_eq!(
            place_overlay(None, &[LEFT, RIGHT], 1, 1.5),
            rect(1920 + 2560 - 36 - 780, -200 + 36, 780, 1020)
        );
    }

    #[test]
    fn a_fully_visible_saved_rectangle_is_kept() {
        let saved = rect(2400, 100, 500, 600);
        assert_eq!(place_overlay(Some(saved), &[LEFT, RIGHT], 0, 1.0), saved);
    }

    #[test]
    fn a_partly_offscreen_rectangle_is_pulled_back_onto_its_monitor() {
        // Hanging off the bottom-right of the right monitor.
        let saved = rect(4300, 1100, 420, 560);
        assert_eq!(
            place_overlay(Some(saved), &[LEFT, RIGHT], 0, 1.0),
            rect(1920 + 2560 - 420, -200 + 1400 - 560, 420, 560)
        );
        // Straddling both monitors: stays on the one it overlaps most.
        let straddling = rect(1800, 100, 420, 560);
        assert_eq!(
            place_overlay(Some(straddling), &[LEFT, RIGHT], 0, 1.0),
            rect(1920, 100, 420, 560)
        );
    }

    #[test]
    fn a_rectangle_on_an_unplugged_monitor_moves_to_the_primary_one() {
        let on_removed_monitor = rect(5000, 300, 420, 560);
        assert_eq!(
            place_overlay(Some(on_removed_monitor), &[LEFT], 0, 1.0),
            rect(1920 - 24 - 420, 24, 420, 560)
        );
    }

    #[test]
    fn a_rectangle_larger_than_its_monitor_is_shrunk_to_fit() {
        let huge = rect(100, 100, 3000, 2000);
        assert_eq!(
            place_overlay(Some(huge), &[LEFT], 0, 1.0),
            rect(0, 0, 1920, 1040)
        );
        // Never below the minimum size, even if saved smaller.
        let tiny = rect(100, 100, 50, 50);
        assert_eq!(
            place_overlay(Some(tiny), &[LEFT], 0, 1.0),
            rect(100, 100, 280, 200)
        );
    }

    #[test]
    fn no_monitors_reported_keeps_the_saved_rectangle_or_the_default() {
        let saved = rect(10, 20, 420, 560);
        assert_eq!(place_overlay(Some(saved), &[], 0, 1.0), saved);
        assert_eq!(place_overlay(None, &[], 0, 1.0), rect(0, 0, 520, 680));
    }
}
