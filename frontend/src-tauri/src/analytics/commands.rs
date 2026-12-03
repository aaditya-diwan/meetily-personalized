//! Telemetry is removed in this fork (Phase 0): there is no analytics client and no
//! analytics network path. These commands keep their names, parameters and return
//! types so existing frontend `invoke` callers and `recording_commands.rs` keep working;
//! every one is an inert no-op. The callers and the consent UI are removed in Phase 0b.
//!
//! Parameter names are part of the Tauri command contract (they map to the JS argument
//! keys), so they are kept even though they are unused.
#![allow(unused_variables, clippy::too_many_arguments)]

use std::collections::HashMap;
use tauri::command;

#[command]
pub async fn init_analytics() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn disable_analytics() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_event(
    event_name: String,
    properties: Option<HashMap<String, String>>,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn identify_user(
    user_id: String,
    properties: Option<HashMap<String, String>>,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_meeting_started(meeting_id: String) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_recording_started(meeting_id: String) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_recording_stopped(
    meeting_id: String,
    duration_seconds: Option<u64>,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_meeting_deleted(meeting_id: String) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_settings_changed(setting_type: String, new_value: String) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_feature_used(feature_name: String) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn is_analytics_enabled() -> bool {
    false
}

/// Returns an empty session id; the frontend treats a falsy id as "no session".
#[command]
pub async fn start_analytics_session(user_id: String) -> Result<String, String> {
    Ok(String::new())
}

#[command]
pub async fn end_analytics_session() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_daily_active_user() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_user_first_launch() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_summary_generation_started(
    model_provider: String,
    model_name: String,
    transcript_length: usize,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_summary_generation_completed(
    model_provider: String,
    model_name: String,
    success: bool,
    duration_seconds: Option<u64>,
    error_message: Option<String>,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_summary_regenerated(
    model_provider: String,
    model_name: String,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_model_changed(
    old_provider: String,
    old_model: String,
    new_provider: String,
    new_model: String,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_custom_prompt_used(prompt_length: usize) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_meeting_ended(
    transcription_provider: String,
    transcription_model: String,
    summary_provider: String,
    summary_model: String,
    total_duration_seconds: Option<f64>,
    active_duration_seconds: f64,
    pause_duration_seconds: f64,
    microphone_device_type: String,
    system_audio_device_type: String,
    chunks_processed: u64,
    transcript_segments_count: u64,
    had_fatal_error: bool,
) -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_analytics_enabled() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_analytics_disabled() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn track_analytics_transparency_viewed() -> Result<(), String> {
    Ok(())
}

#[command]
pub async fn is_analytics_session_active() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // Before and after init, in order: init must not switch anything on.
    #[tokio::test]
    async fn analytics_commands_are_inert_no_ops() {
        assert_eq!(
            track_event("app_started".to_string(), None).await,
            Ok(()),
            "tracking before init must be a silent no-op, not an error"
        );

        init_analytics().await.unwrap();
        assert!(
            !is_analytics_enabled().await,
            "init_analytics must never enable a telemetry client"
        );
        assert_eq!(identify_user("user".to_string(), None).await, Ok(()));
        assert_eq!(track_event("app_started".to_string(), None).await, Ok(()));
        assert!(!is_analytics_session_active().await);
    }

    #[test]
    fn no_telemetry_client_dependency() {
        let manifest = include_str!("../../Cargo.toml");
        assert!(
            !manifest.contains("posthog"),
            "Cargo.toml must not depend on a PostHog client"
        );
    }
}
