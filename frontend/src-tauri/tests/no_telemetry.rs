//! Guards for the Meeting Copilot fork's telemetry removal (Phase 0, moved here in Phase 0b
//! when the analytics command stubs were deleted).

#[test]
fn no_telemetry_client_dependency() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        !manifest.contains("posthog"),
        "Cargo.toml must not depend on a PostHog client"
    );
}
