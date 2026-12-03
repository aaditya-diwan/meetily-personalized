use crate::api::{TranscriptSearchResult, TranscriptSegment};
use crate::audio::speaker::Speaker;
use chrono::Utc;
use log::{error, info};
use sqlx::{Connection, Error as SqlxError, SqlitePool};
use uuid::Uuid;

pub struct TranscriptsRepository;

impl TranscriptsRepository {
    /// Saves a new meeting and its associated transcript segments.
    /// This function uses a transaction to ensure that either both the meeting
    /// and all its transcripts are saved, or none of them are.
    pub async fn save_transcript(
        pool: &SqlitePool,
        meeting_title: &str,
        transcripts: &[TranscriptSegment],
        folder_path: Option<String>,
    ) -> Result<String, SqlxError> {
        Self::save_transcript_into(pool, None, meeting_title, transcripts, folder_path).await
    }

    /// Like `save_transcript`, but into `existing_meeting_id` (a meeting picked from the
    /// calendar, Meeting Copilot Phase 6) when that meeting still exists.
    pub async fn save_transcript_into(
        pool: &SqlitePool,
        existing_meeting_id: Option<&str>,
        meeting_title: &str,
        transcripts: &[TranscriptSegment],
        folder_path: Option<String>,
    ) -> Result<String, SqlxError> {
        let mut conn = pool.acquire().await?;
        let mut transaction = conn.begin().await?;

        let now = Utc::now();

        // 1a. A picked meeting that still exists: record into it.
        if let Some(existing) = existing_meeting_id {
            let updated = sqlx::query(
                "UPDATE meetings SET folder_path = COALESCE(?, folder_path), updated_at = ?, planned = 0 WHERE id = ?",
            )
            .bind(&folder_path)
            .bind(now)
            .bind(existing)
            .execute(&mut *transaction)
            .await?;
            if updated.rows_affected() == 1 {
                info!("Saving transcripts into existing meeting {}", existing);
                return Self::insert_segments(transaction, existing.to_string(), transcripts).await;
            }
        }

        // 1b. Otherwise create the new meeting
        let meeting_id = format!("meeting-{}", Uuid::new_v4());
        let result = sqlx::query(
            "INSERT INTO meetings (id, title, created_at, updated_at, folder_path) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&meeting_id)
        .bind(meeting_title)
        .bind(now)
        .bind(now)
        .bind(&folder_path)
        .execute(&mut *transaction)
        .await;

        if let Err(e) = result {
            error!("Failed to create meeting with id: {}", meeting_id);
            transaction.rollback().await?;
            return Err(e);
        }

        info!("Successfully created meeting with id: {}", meeting_id);
        Self::insert_segments(transaction, meeting_id, transcripts).await
    }

    /// Insert the segments for `meeting_id` and commit.
    async fn insert_segments(
        mut transaction: sqlx::Transaction<'_, sqlx::Sqlite>,
        meeting_id: String,
        transcripts: &[TranscriptSegment],
    ) -> Result<String, SqlxError> {
        // 2. Save each transcript segment with audio timing fields
        for segment in transcripts {
            let transcript_id = format!("transcript-{}", Uuid::new_v4());
            let result = sqlx::query(
                "INSERT INTO transcripts (id, meeting_id, transcript, timestamp, audio_start_time, audio_end_time, duration, speaker)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(&transcript_id)
            .bind(&meeting_id)
            .bind(&segment.text)
            .bind(&segment.timestamp)
            .bind(segment.audio_start_time)
            .bind(segment.audio_end_time)
            .bind(segment.duration)
            // Only the two known labels are stored; anything else is no label.
            .bind(
                segment
                    .speaker
                    .as_deref()
                    .and_then(Speaker::from_column)
                    .map(Speaker::as_column),
            )
            .execute(&mut *transaction)
            .await;

            if let Err(e) = result {
                error!(
                    "Failed to save transcript segment for meeting {}",
                    meeting_id
                );
                transaction.rollback().await?;
                return Err(e);
            }
        }

        info!(
            "Successfully saved {} transcript segments for meeting {}",
            transcripts.len(),
            meeting_id
        );

        // Commit the transaction
        transaction.commit().await?;

        Ok(meeting_id)
    }

    /// Searches for a query string within the transcripts.
    /// It returns a list of matching transcripts with context.
    pub async fn search_transcripts(
        pool: &SqlitePool,
        query: &str,
    ) -> Result<Vec<TranscriptSearchResult>, SqlxError> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }

        let search_query = format!("%{}%", query.to_lowercase());

        let rows = sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT m.id, m.title, t.transcript, t.timestamp
             FROM meetings m
             JOIN transcripts t ON m.id = t.meeting_id
             WHERE LOWER(t.transcript) LIKE ?",
        )
        .bind(&search_query)
        .fetch_all(pool)
        .await?;

        let results = rows
            .into_iter()
            .map(|(id, title, transcript, timestamp)| {
                let match_context = Self::get_match_context(&transcript, query);
                TranscriptSearchResult {
                    id,
                    title,
                    match_context,
                    timestamp,
                }
            })
            .collect();

        Ok(results)
    }

    /// Helper function to extract a snippet of text around the first match of a query.
    fn get_match_context(transcript: &str, query: &str) -> String {
        let transcript_lower = transcript.to_lowercase();
        let query_lower = query.to_lowercase();

        match transcript_lower.find(&query_lower) {
            Some(match_index) => {
                let start_index = match_index.saturating_sub(100);
                let end_index = (match_index + query.len() + 100).min(transcript.len());

                let mut context = String::new();
                if start_index > 0 {
                    context.push_str("...");
                }
                context.push_str(&transcript[start_index..end_index]);
                if end_index < transcript.len() {
                    context.push_str("...");
                }
                context
            }
            None => transcript.chars().take(200).collect(), // Fallback to the start of the transcript
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::repositories::meeting::MeetingsRepository;
    use sqlx::sqlite::SqlitePoolOptions;

    fn segment(text: &str, start: f64, speaker: Option<&str>) -> TranscriptSegment {
        TranscriptSegment {
            id: text.to_string(),
            text: text.to_string(),
            timestamp: "10:00:00".to_string(),
            audio_start_time: Some(start),
            audio_end_time: Some(start + 1.0),
            duration: Some(1.0),
            speaker: speaker.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn speaker_labels_are_saved_and_loaded() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let segments = [
            segment("a", 0.0, Some("mic")),
            segment("b", 1.0, Some("system")),
            segment("c", 2.0, None),
            segment("d", 3.0, Some("not-a-speaker")),
        ];
        let meeting_id =
            TranscriptsRepository::save_transcript(&pool, "Synthetic", &segments, None)
                .await
                .unwrap();
        let (rows, total) =
            MeetingsRepository::get_meeting_transcripts_paginated(&pool, &meeting_id, 10, 0)
                .await
                .unwrap();
        assert_eq!(total, 4);
        let speakers: Vec<Option<&str>> = rows.iter().map(|r| r.speaker.as_deref()).collect();
        assert_eq!(speakers, vec![Some("mic"), Some("system"), None, None]);
    }

    async fn memory_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    fn planned(event_id: &str, title: &str) -> crate::calendar::events::PlannedMeeting {
        crate::calendar::events::PlannedMeeting {
            calendar_event_id: event_id.to_string(),
            title: title.to_string(),
            scheduled_start: "2026-12-04T10:00:00+05:30".to_string(),
            scheduled_end: "2026-12-04T10:30:00+05:30".to_string(),
            attendees_json: r#"[{"name":"Sam","email":"sam@example.com"}]"#.to_string(),
        }
    }

    #[tokio::test]
    async fn an_event_occurrence_becomes_one_planned_meeting() {
        let pool = memory_pool().await;
        let first = MeetingsRepository::upsert_planned_meeting(&pool, &planned("ev_1", "Sync"))
            .await
            .unwrap();
        // Picking it again (title changed in the calendar) reuses the record and updates it.
        let again =
            MeetingsRepository::upsert_planned_meeting(&pool, &planned("ev_1", "Sync (moved)"))
                .await
                .unwrap();
        assert_eq!(first, again);
        let other = MeetingsRepository::upsert_planned_meeting(&pool, &planned("ev_2", "Sync"))
            .await
            .unwrap();
        assert_ne!(first, other);

        let row: (String, i64, String, Option<String>) = sqlx::query_as(
            "SELECT title, planned, scheduled_start, attendees FROM meetings WHERE id = ?",
        )
        .bind(&first)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(row.0, "Sync (moved)");
        assert_eq!(row.1, 1);
        assert_eq!(row.2, "2026-12-04T10:00:00+05:30");
        assert!(row.3.unwrap().contains("sam@example.com"));
    }

    #[tokio::test]
    async fn recording_goes_into_the_picked_meeting() {
        let pool = memory_pool().await;
        let picked = MeetingsRepository::upsert_planned_meeting(&pool, &planned("ev_1", "Sync"))
            .await
            .unwrap();
        let saved = TranscriptsRepository::save_transcript_into(
            &pool,
            Some(&picked),
            "Sync",
            &[segment("hello", 0.0, Some("mic"))],
            Some("C:/meetings/Sync".to_string()),
        )
        .await
        .unwrap();
        assert_eq!(saved, picked);
        let (planned, folder): (i64, Option<String>) =
            sqlx::query_as("SELECT planned, folder_path FROM meetings WHERE id = ?")
                .bind(&picked)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(planned, 0);
        assert_eq!(folder.as_deref(), Some("C:/meetings/Sync"));
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM meetings")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count.0, 1);

        // A picked meeting deleted in the meantime: the recording gets a new meeting.
        let fresh = TranscriptsRepository::save_transcript_into(
            &pool,
            Some("meeting-gone"),
            "Sync",
            &[segment("hi", 0.0, None)],
            None,
        )
        .await
        .unwrap();
        assert_ne!(fresh, "meeting-gone");
        assert_ne!(fresh, picked);
    }
}
