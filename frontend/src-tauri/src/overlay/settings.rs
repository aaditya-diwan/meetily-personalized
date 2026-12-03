//! The overlay's saved state: where it was, how big, how see-through, and its text size.

use super::geometry::Rect;
use serde::{Deserialize, Serialize};

pub const DEFAULT_OPACITY: f64 = 0.85;
pub const MIN_OPACITY: f64 = 0.3;
pub const DEFAULT_FONT_PX: u32 = 15;
pub const MIN_FONT_PX: u32 = 10;
pub const MAX_FONT_PX: u32 = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    /// Last position and size in physical pixels; `None` until the overlay is first moved.
    pub rect: Option<Rect>,
    pub opacity: f64,
    pub font_px: u32,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            rect: None,
            opacity: DEFAULT_OPACITY,
            font_px: DEFAULT_FONT_PX,
        }
    }
}

impl OverlaySettings {
    /// Bring hand-edited or corrupt values back into range.
    pub fn normalized(self) -> Self {
        let opacity = if self.opacity.is_finite() {
            self.opacity.clamp(MIN_OPACITY, 1.0)
        } else {
            DEFAULT_OPACITY
        };
        Self {
            rect: self.rect,
            opacity,
            font_px: self.font_px.clamp(MIN_FONT_PX, MAX_FONT_PX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_partial_settings_use_the_approved_defaults() {
        let empty: OverlaySettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, OverlaySettings::default());
        assert_eq!(empty.opacity, 0.85);
        assert_eq!(empty.font_px, 15);

        let partial: OverlaySettings = serde_json::from_str(r#"{"opacity": 0.5}"#).unwrap();
        assert_eq!(partial.opacity, 0.5);
        assert_eq!(partial.font_px, 15);
        assert_eq!(partial.rect, None);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let wild = OverlaySettings {
            rect: None,
            opacity: 0.0,
            font_px: 200,
        }
        .normalized();
        assert_eq!(wild.opacity, MIN_OPACITY);
        assert_eq!(wild.font_px, MAX_FONT_PX);

        let other_way = OverlaySettings {
            rect: None,
            opacity: 7.0,
            font_px: 1,
        }
        .normalized();
        assert_eq!(other_way.opacity, 1.0);
        assert_eq!(other_way.font_px, MIN_FONT_PX);

        let not_a_number = OverlaySettings {
            rect: None,
            opacity: f64::NAN,
            font_px: 15,
        }
        .normalized();
        assert_eq!(not_a_number.opacity, DEFAULT_OPACITY);
    }
}
