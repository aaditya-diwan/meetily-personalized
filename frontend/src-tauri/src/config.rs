/// Application configuration constants
///
/// Centralized definitions for default models and settings.
/// Used by database initialization and onboarding.

/// Default Parakeet model for transcription when no preference is configured.
/// This is the quantized version optimized for speed.
pub const DEFAULT_PARAKEET_MODEL: &str = "parakeet-tdt-0.6b-v3-int8";
