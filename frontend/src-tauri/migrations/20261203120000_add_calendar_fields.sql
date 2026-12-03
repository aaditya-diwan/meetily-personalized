-- Meeting Copilot Phase 6: meetings picked from Google Calendar.
-- A planned meeting exists before it is recorded; recording into it clears `planned`.
ALTER TABLE meetings ADD COLUMN calendar_event_id TEXT;
ALTER TABLE meetings ADD COLUMN scheduled_start TEXT;
ALTER TABLE meetings ADD COLUMN scheduled_end TEXT;
-- JSON array of {"name": string|null, "email": string}
ALTER TABLE meetings ADD COLUMN attendees TEXT;
ALTER TABLE meetings ADD COLUMN planned INTEGER NOT NULL DEFAULT 0;

-- Each event occurrence maps to at most one meeting.
CREATE UNIQUE INDEX IF NOT EXISTS idx_meetings_calendar_event_id
    ON meetings(calendar_event_id) WHERE calendar_event_id IS NOT NULL;
