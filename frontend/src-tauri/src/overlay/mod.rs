//! The capture-protected overlay window (Meeting Copilot Phase 1).

pub mod geometry;
mod native;
pub mod settings;
pub mod window;

use serde::Serialize;

/// Whether screen capture can see the overlay, read back from Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionStatus {
    /// `WDA_EXCLUDEFROMCAPTURE`: captures show nothing where the overlay is.
    Excluded,
    /// `WDA_MONITOR`: captures show a black box (Windows before 10 2004).
    BlackedOut,
    /// No protection: the overlay shows up in captures.
    Visible,
    /// The state couldn't be read (window missing, or not Windows).
    Unknown,
}

/// Map a `GetWindowDisplayAffinity` value to a status.
pub fn protection_status_from_affinity(affinity: u32) -> ProtectionStatus {
    match affinity {
        0x11 => ProtectionStatus::Excluded,
        0x01 => ProtectionStatus::BlackedOut,
        0x00 => ProtectionStatus::Visible,
        _ => ProtectionStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_affinity_values_map_to_statuses() {
        assert_eq!(
            protection_status_from_affinity(0x11),
            ProtectionStatus::Excluded
        );
        assert_eq!(
            protection_status_from_affinity(0x01),
            ProtectionStatus::BlackedOut
        );
        assert_eq!(
            protection_status_from_affinity(0x00),
            ProtectionStatus::Visible
        );
        assert_eq!(
            protection_status_from_affinity(0x42),
            ProtectionStatus::Unknown
        );
    }
}
