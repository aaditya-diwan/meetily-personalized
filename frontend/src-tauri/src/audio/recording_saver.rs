use anyhow::Result;
use log::{error, info, warn};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::audio_processing::create_meeting_folder;

/// Structured transcript segment for JSON export
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub id: String,
    pub text: String,
    pub audio_start_time: f64, // Seconds from recording start
    pub audio_end_time: f64,   // Seconds from recording start
    pub duration: f64,         // Segment duration in seconds
    pub display_time: String,  // Formatted time for display like "[02:15]"
    pub confidence: f32,
    pub sequence_id: u64,
    /// Meeting Copilot: "mic" (Me) or "system" (Others). Absent in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

impl TranscriptSegment {
    /// The segment saved for one live `transcript-update`.
    pub fn from_update(update: &crate::audio::transcription::TranscriptUpdate) -> Self {
        Self {
            id: format!("seg_{}", update.sequence_id),
            text: update.text.clone(),
            audio_start_time: update.audio_start_time,
            audio_end_time: update.audio_end_time,
            duration: update.duration,
            display_time: update.timestamp.clone(), // Use wall-clock timestamp for display
            confidence: update.confidence,
            sequence_id: update.sequence_id,
            speaker: update.speaker.clone(),
        }
    }
}

/// Meeting metadata structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeetingMetadata {
    pub version: String,
    pub meeting_id: Option<String>,
    pub meeting_name: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub duration_seconds: Option<f64>,
    pub devices: DeviceInfo,
    pub audio_file: String,
    pub transcript_file: String,
    pub sample_rate: u32,
    pub status: String, // "recording", "completed", "error"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub microphone: Option<String>,
    pub system_audio: Option<String>,
}

/// Keeps the meeting folder's transcripts and metadata up to date during a recording.
/// Audio is never saved.
pub struct RecordingSaver {
    meeting_folder: Option<PathBuf>,
    meeting_name: Option<String>,
    metadata: Option<MeetingMetadata>,
    transcript_segments: Arc<Mutex<Vec<TranscriptSegment>>>,
    scratch: bool,
}

impl RecordingSaver {
    pub fn new() -> Self {
        Self {
            meeting_folder: None,
            meeting_name: None,
            metadata: None,
            transcript_segments: Arc::new(Mutex::new(Vec::new())),
            scratch: false,
        }
    }

    /// A scratch session (Meeting Copilot Phase 5) creates no meeting folder and writes nothing.
    pub fn set_scratch(&mut self, scratch: bool) {
        self.scratch = scratch;
    }

    /// Set the meeting name for this recording session
    pub fn set_meeting_name(&mut self, name: Option<String>) {
        self.meeting_name = name;
    }

    /// Set device information in metadata
    pub fn set_device_info(&mut self, mic_name: Option<String>, sys_name: Option<String>) {
        if let Some(ref mut metadata) = self.metadata {
            metadata.devices.microphone = mic_name;
            metadata.devices.system_audio = sys_name;

            // Write updated metadata to disk if folder exists
            if let Some(folder) = &self.meeting_folder {
                let metadata_clone = metadata.clone();
                if let Err(_) = self.write_metadata(folder, &metadata_clone) {
                    warn!("Failed to update metadata with device info");
                }
            }
        }
    }

    /// Add or update a structured transcript segment (upserts based on sequence_id)
    /// Also saves incrementally to disk
    pub fn add_transcript_segment(&self, segment: TranscriptSegment) {
        if let Ok(mut segments) = self.transcript_segments.lock() {
            // Check if segment with same sequence_id exists (update it)
            if let Some(existing) = segments
                .iter_mut()
                .find(|s| s.sequence_id == segment.sequence_id)
            {
                *existing = segment.clone();
                info!(
                    "Updated transcript segment {} (seq: {}) - total segments: {}",
                    segment.id,
                    segment.sequence_id,
                    segments.len()
                );
            } else {
                // New segment, add it
                segments.push(segment.clone());
                info!(
                    "Added new transcript segment {} (seq: {}) - total segments: {}",
                    segment.id,
                    segment.sequence_id,
                    segments.len()
                );
            }
        } else {
            error!(
                "Failed to lock transcript segments for adding segment {}",
                segment.id
            );
        }

        // NEW: Save incrementally to disk
        if let Some(folder) = &self.meeting_folder {
            if let Err(_) = self.write_transcripts_json(folder) {
                warn!("Failed to write incremental transcript update");
            }
        }
    }

    /// Legacy method for backward compatibility - converts text to basic segment
    pub fn add_transcript_chunk(&self, text: String) {
        let segment = TranscriptSegment {
            id: format!("seg_{}", chrono::Utc::now().timestamp_millis()),
            text,
            audio_start_time: 0.0,
            audio_end_time: 0.0,
            duration: 0.0,
            display_time: "[00:00]".to_string(),
            confidence: 1.0,
            sequence_id: 0,
            speaker: None,
        };
        self.add_transcript_segment(segment);
    }

    /// Create the meeting folder for transcripts and metadata (no audio).
    pub fn start(&mut self) {
        let base_folder = super::recording_preferences::get_default_recordings_folder();
        self.start_in(base_folder);
    }

    /// Same as `start`, with the base recordings folder supplied by the caller.
    pub(crate) fn start_in(&mut self, base_folder: PathBuf) {
        if self.scratch {
            info!("Starting scratch session: no meeting folder");
            return;
        }
        info!("Starting recording without audio saving (transcripts only)");
        if let Some(name) = self.meeting_name.clone() {
            match self.initialize_meeting_folder(&base_folder, &name) {
                Ok(()) => info!("Successfully initialized meeting folder (transcripts only)"),
                Err(_) => {
                    error!("Failed to initialize recording storage");
                }
            }
        }
    }

    /// Initialize meeting folder structure and metadata
    fn initialize_meeting_folder(
        &mut self,
        base_folder: &PathBuf,
        meeting_name: &str,
    ) -> Result<()> {
        let meeting_folder = create_meeting_folder(base_folder, meeting_name, false)?;

        // Create initial metadata
        let metadata = MeetingMetadata {
            version: "1.0".to_string(),
            meeting_id: None, // Will be set by backend
            meeting_name: Some(meeting_name.to_string()),
            created_at: chrono::Utc::now().to_rfc3339(),
            completed_at: None,
            duration_seconds: None,
            devices: DeviceInfo {
                microphone: None, // Could be enhanced to store actual device names
                system_audio: None,
            },
            audio_file: String::new(), // audio is never saved
            transcript_file: "transcripts.json".to_string(),
            sample_rate: 48000,
            status: "recording".to_string(),
        };

        // Write initial metadata.json
        self.write_metadata(&meeting_folder, &metadata)?;

        self.meeting_folder = Some(meeting_folder);
        self.metadata = Some(metadata);

        Ok(())
    }

    /// Write metadata.json to disk (atomic write with temp file)
    fn write_metadata(&self, folder: &PathBuf, metadata: &MeetingMetadata) -> Result<()> {
        let metadata_path = folder.join("metadata.json");
        let temp_path = folder.join(".metadata.json.tmp");

        let json_string = serde_json::to_string_pretty(metadata)?;
        std::fs::write(&temp_path, json_string)?;
        std::fs::rename(&temp_path, &metadata_path)?; // Atomic

        Ok(())
    }

    /// Write transcripts.json to disk (atomic write with temp file and validation)
    fn write_transcripts_json(&self, folder: &PathBuf) -> Result<()> {
        // Clone segments to avoid holding lock during I/O
        let segments_clone = if let Ok(segments) = self.transcript_segments.lock() {
            segments.clone()
        } else {
            error!("Failed to lock transcript segments for writing");
            return Err(anyhow::anyhow!("Failed to lock transcript segments"));
        };

        info!(
            "Writing {} transcript segments to JSON",
            segments_clone.len()
        );

        let transcript_path = folder.join("transcripts.json");
        let temp_path = folder.join(".transcripts.json.tmp");

        // Create JSON structure
        let json = serde_json::json!({
            "version": "1.0",
            "segments": segments_clone,
            "last_updated": chrono::Utc::now().to_rfc3339(),
            "total_segments": segments_clone.len()
        });

        // Serialize to pretty JSON string
        let json_string = serde_json::to_string_pretty(&json).map_err(|e| {
            error!("Failed to serialize transcripts to JSON: {}", e);
            anyhow::anyhow!("JSON serialization failed: {}", e)
        })?;

        // Write to temp file with error handling
        std::fs::write(&temp_path, &json_string).map_err(|e| {
            error!("Failed to write transcript temp file");
            anyhow::anyhow!("Failed to write temp file: {}", e)
        })?;

        // Verify temp file was written correctly
        if !temp_path.exists() {
            error!("Temp transcript file does not exist after write");
            return Err(anyhow::anyhow!("Temp file verification failed"));
        }

        // Atomic rename
        std::fs::rename(&temp_path, &transcript_path).map_err(|e| {
            error!("Failed to replace transcript file");
            anyhow::anyhow!("Failed to rename transcript file: {}", e)
        })?;

        info!(
            "✅ Successfully wrote transcripts.json with {} segments",
            segments_clone.len()
        );
        Ok(())
    }

    /// Stop draining audio and finalize transcripts.json and metadata.json (status, duration).
    pub async fn stop(&mut self, recording_duration: Option<f64>) {
        info!("Stopping recording saver");

        let Some(folder) = self.meeting_folder.clone() else {
            return;
        };
        if self.write_transcripts_json(&folder).is_err() {
            error!("Failed to write final transcripts");
        }
        if let Some(mut metadata) = self.metadata.clone() {
            metadata.status = "completed".to_string();
            metadata.completed_at = Some(chrono::Utc::now().to_rfc3339());
            // Prefer the recording state's duration; fall back to the last transcript segment.
            metadata.duration_seconds = recording_duration.or_else(|| {
                self.transcript_segments
                    .lock()
                    .ok()
                    .and_then(|segments| segments.last().map(|seg| seg.audio_end_time))
            });
            if self.write_metadata(&folder, &metadata).is_err() {
                error!("Failed to update metadata to completed");
            }
        }

        if let Ok(mut segments) = self.transcript_segments.lock() {
            segments.clear();
        }
    }

    /// Get the meeting folder path (for passing to backend)
    pub fn get_meeting_folder(&self) -> Option<&PathBuf> {
        self.meeting_folder.as_ref()
    }

    /// Get accumulated transcript segments (for reload sync)
    pub fn get_transcript_segments(&self) -> Vec<TranscriptSegment> {
        if let Ok(segments) = self.transcript_segments.lock() {
            segments.clone()
        } else {
            Vec::new()
        }
    }

    /// Get meeting name (for reload sync)
    pub fn get_meeting_name(&self) -> Option<String> {
        self.meeting_name.clone()
    }
}

impl Default for RecordingSaver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn saved_segments_keep_the_speaker_and_old_files_still_load() {
        let update = crate::audio::transcription::TranscriptUpdate {
            text: "synthetic".to_string(),
            timestamp: "10:00:00".to_string(),
            source: "Audio".to_string(),
            sequence_id: 7,
            chunk_start_time: 1.5,
            is_partial: false,
            confidence: 0.9,
            audio_start_time: 1.5,
            audio_end_time: 3.0,
            duration: 1.5,
            speaker: Some("system".to_string()),
        };
        let segment = TranscriptSegment::from_update(&update);
        assert_eq!(segment.id, "seg_7");
        assert_eq!(segment.speaker.as_deref(), Some("system"));
        let json = serde_json::to_value(&segment).unwrap();
        assert_eq!(json["speaker"], "system");

        // transcripts.json written before Phase 3 has no speaker field.
        let old = r#"{"id":"seg_1","text":"t","audio_start_time":0.0,"audio_end_time":1.0,
            "duration":1.0,"display_time":"[00:00]","confidence":1.0,"sequence_id":1}"#;
        let loaded: TranscriptSegment = serde_json::from_str(old).unwrap();
        assert_eq!(loaded.speaker, None);
    }

    fn entries_under(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            out.push(path.clone());
            if path.is_dir() {
                entries_under(&path, out);
            }
        }
    }

    #[tokio::test]
    async fn recording_writes_no_audio() {
        // Older installs store auto_save = true (the upstream default). No audio may reach disk;
        // the saver has no audio input at all, so only transcripts and metadata can be written.
        let base = tempfile::tempdir().unwrap();
        let mut saver = RecordingSaver::new();
        saver.set_meeting_name(Some("Synthetic tone".to_string()));
        saver.start_in(base.path().to_path_buf());
        saver.stop(Some(35.0)).await;

        let mut entries = Vec::new();
        entries_under(base.path(), &mut entries);
        let meeting_folder = saver.get_meeting_folder().expect("meeting folder").clone();
        let unexpected: Vec<_> = entries
            .iter()
            .filter(|p| **p != meeting_folder)
            .filter(|p| p.is_dir() || p.extension().map_or(true, |ext| ext != "json"))
            .collect();
        assert!(
            unexpected.is_empty(),
            "audio artefacts written: {:?}",
            unexpected
        );

        let metadata: MeetingMetadata = serde_json::from_str(
            &std::fs::read_to_string(meeting_folder.join("metadata.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(metadata.audio_file, "");
    }

    #[tokio::test]
    async fn scratch_recording_writes_nothing() {
        let base = tempfile::tempdir().unwrap();
        let mut saver = RecordingSaver::new();
        saver.set_meeting_name(Some("Scratch".to_string()));
        saver.set_scratch(true);
        saver.start_in(base.path().to_path_buf());
        saver.add_transcript_segment(TranscriptSegment {
            id: "seg_1".to_string(),
            text: "synthetic words".to_string(),
            audio_start_time: 0.0,
            audio_end_time: 2.0,
            duration: 2.0,
            display_time: "[00:00]".to_string(),
            confidence: 1.0,
            sequence_id: 1,
            speaker: None,
        });
        saver.stop(Some(2.0)).await;

        let mut entries = Vec::new();
        entries_under(base.path(), &mut entries);
        assert!(entries.is_empty(), "scratch session wrote {:?}", entries);
        assert!(saver.get_meeting_folder().is_none());
    }
}
