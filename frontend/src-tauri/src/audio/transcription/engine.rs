// audio/transcription/engine.rs
//
// TranscriptionEngine enum and model initialization/validation logic.

use super::provider::TranscriptionProvider;
use log::{info, warn};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime};

// ============================================================================
// TRANSCRIPTION ENGINE ENUM
// ============================================================================

// Transcription engine abstraction to support multiple providers
pub enum TranscriptionEngine {
    Parakeet(Arc<crate::parakeet_engine::ParakeetEngine>), // Direct access (backward compat)
    Provider(Arc<dyn TranscriptionProvider>),              // Trait-based (preferred for new code)
}

impl TranscriptionEngine {
    /// Check if the engine has a model loaded
    pub async fn is_model_loaded(&self) -> bool {
        match self {
            Self::Parakeet(engine) => engine.is_model_loaded().await,
            Self::Provider(provider) => provider.is_model_loaded().await,
        }
    }

    /// Get the current model name
    pub async fn get_current_model(&self) -> Option<String> {
        match self {
            Self::Parakeet(engine) => engine.get_current_model().await,
            Self::Provider(provider) => provider.get_current_model().await,
        }
    }

    /// Get the provider name for logging
    pub fn provider_name(&self) -> &str {
        match self {
            Self::Parakeet(_) => "Parakeet (direct)",
            Self::Provider(provider) => provider.provider_name(),
        }
    }
}

/// Local engine that a stored transcript provider runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalEngine {
    Parakeet,
}

/// Map the stored transcript provider to the local engine that serves it.
/// Parakeet is the only local engine; 'localWhisper' can still be stored by
/// installs that predate Whisper's removal, so it runs on Parakeet too.
pub(crate) fn local_engine_for_provider(provider: &str) -> Result<LocalEngine, String> {
    match provider {
        "parakeet" | "localWhisper" => Ok(LocalEngine::Parakeet),
        other => Err(format!(
            "Provider '{}' is not supported for local transcription. Please select 'parakeet'.",
            other
        )),
    }
}

// ============================================================================
// MODEL VALIDATION AND INITIALIZATION
// ============================================================================

/// Validate that transcription models (Whisper or Parakeet) are ready before starting recording
pub async fn validate_transcription_model_ready<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<(), String> {
    // Check transcript configuration to determine which engine to validate
    let config =
        match crate::api::api::api_get_transcript_config(app.clone(), app.clone().state(), None)
            .await
        {
            Ok(Some(config)) => {
                info!(
                    "📝 Found transcript config - provider: {}, model: {}",
                    config.provider, config.model
                );
                config
            }
            Ok(None) => {
                info!("📝 No transcript config found, defaulting to parakeet");
                crate::api::api::TranscriptConfig {
                    provider: "parakeet".to_string(),
                    model: crate::config::DEFAULT_PARAKEET_MODEL.to_string(),
                    api_key: None,
                }
            }
            Err(e) => {
                warn!(
                    "⚠️ Failed to get transcript config: {}, defaulting to parakeet",
                    e
                );
                crate::api::api::TranscriptConfig {
                    provider: "parakeet".to_string(),
                    model: crate::config::DEFAULT_PARAKEET_MODEL.to_string(),
                    api_key: None,
                }
            }
        };

    // Validate based on provider
    match local_engine_for_provider(&config.provider) {
        Ok(LocalEngine::Parakeet) => {
            info!("🔍 Validating Parakeet model...");
            // Ensure parakeet engine is initialized first
            if let Err(init_error) = crate::parakeet_engine::commands::parakeet_init().await {
                warn!("❌ Failed to initialize Parakeet engine: {}", init_error);
                return Err(format!(
                    "Failed to initialize Parakeet speech recognition: {}",
                    init_error
                ));
            }

            // Use the validation command that includes auto-discovery and loading
            match crate::parakeet_engine::commands::parakeet_validate_model_ready_with_config(app)
                .await
            {
                Ok(model_name) => {
                    info!(
                        "✅ Parakeet model validation successful: {} is ready",
                        model_name
                    );
                    Ok(())
                }
                Err(e) => {
                    warn!("❌ Parakeet model validation failed: {}", e);
                    Err(e)
                }
            }
        }
        Err(e) => {
            warn!(
                "❌ Unsupported transcription provider for local recording: {}",
                config.provider
            );
            Err(e)
        }
    }
}

/// Get or initialize the appropriate transcription engine based on provider configuration
pub async fn get_or_init_transcription_engine<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<TranscriptionEngine, String> {
    // Get provider configuration from API
    let config =
        match crate::api::api::api_get_transcript_config(app.clone(), app.clone().state(), None)
            .await
        {
            Ok(Some(config)) => {
                info!(
                    "📝 Transcript config - provider: {}, model: {}",
                    config.provider, config.model
                );
                config
            }
            Ok(None) => {
                info!("📝 No transcript config found, defaulting to parakeet");
                crate::api::api::TranscriptConfig {
                    provider: "parakeet".to_string(),
                    model: crate::config::DEFAULT_PARAKEET_MODEL.to_string(),
                    api_key: None,
                }
            }
            Err(e) => {
                warn!(
                    "⚠️ Failed to get transcript config: {}, defaulting to parakeet",
                    e
                );
                crate::api::api::TranscriptConfig {
                    provider: "parakeet".to_string(),
                    model: crate::config::DEFAULT_PARAKEET_MODEL.to_string(),
                    api_key: None,
                }
            }
        };

    // Initialize the appropriate engine based on provider
    match local_engine_for_provider(&config.provider)? {
        LocalEngine::Parakeet => {
            info!("🦜 Initializing Parakeet transcription engine");

            // Get Parakeet engine
            let engine = {
                let guard = crate::parakeet_engine::commands::PARAKEET_ENGINE
                    .lock()
                    .unwrap();
                guard.as_ref().cloned()
            };

            match engine {
                Some(engine) => {
                    // Check if model is loaded
                    if engine.is_model_loaded().await {
                        let model_name = engine
                            .get_current_model()
                            .await
                            .unwrap_or_else(|| "unknown".to_string());
                        info!("✅ Parakeet model '{}' already loaded", model_name);
                        Ok(TranscriptionEngine::Parakeet(engine))
                    } else {
                        Err("Parakeet engine initialized but no model loaded. This should not happen after validation.".to_string())
                    }
                }
                None => Err(
                    "Parakeet engine not initialized. This should not happen after validation."
                        .to_string(),
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parakeet_provider_runs_on_parakeet() {
        assert_eq!(
            local_engine_for_provider("parakeet"),
            Ok(LocalEngine::Parakeet)
        );
    }

    #[test]
    fn legacy_local_whisper_provider_runs_on_parakeet() {
        // Whisper was removed; installs that still store 'localWhisper' must keep recording.
        assert_eq!(
            local_engine_for_provider("localWhisper"),
            Ok(LocalEngine::Parakeet)
        );
    }

    #[test]
    fn cloud_provider_is_rejected_for_local_transcription() {
        assert!(local_engine_for_provider("deepgram").is_err());
    }
}
