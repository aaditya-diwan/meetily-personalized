//! Google Calendar events (Meeting Copilot Phase 6). Pure: the date window, the request URL,
//! reading `events.list` responses and turning an event into a planned meeting.
//!
//! Checked against developers.google.com/calendar/api/v3/reference/events and events/list
//! (2026-12-03). With `singleEvents=true` every occurrence of a recurring event has its own `id`.

use chrono::{DateTime, Duration, FixedOffset, SecondsFormat, TimeZone};
use serde::{Deserialize, Serialize};

pub const EVENTS_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
/// Today plus the next 7 days.
pub const DAYS_SHOWN: i64 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attendee {
    pub name: Option<String>,
    pub email: String,
}

/// An event the user can pick as a meeting.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalendarEvent {
    /// Unique per occurrence.
    pub id: String,
    pub title: String,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub attendees: Vec<Attendee>,
    pub recurring: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventsPage {
    pub events: Vec<CalendarEvent>,
    pub next_page_token: Option<String>,
}

/// From the start of today (local time of `now`) to the start of the day after the window.
pub fn query_window(now: DateTime<FixedOffset>) -> (DateTime<FixedOffset>, DateTime<FixedOffset>) {
    let midnight = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .expect("midnight exists");
    let start = now
        .offset()
        .from_local_datetime(&midnight)
        .single()
        .unwrap_or(now);
    (start, start + Duration::days(DAYS_SHOWN))
}

/// The `events.list` request for the window, one page at a time.
pub fn events_url(
    time_min: DateTime<FixedOffset>,
    time_max: DateTime<FixedOffset>,
    page_token: Option<&str>,
) -> String {
    let mut url = url::Url::parse(EVENTS_URL).expect("valid constant URL");
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair(
                "timeMin",
                &time_min.to_rfc3339_opts(SecondsFormat::Secs, true),
            )
            .append_pair(
                "timeMax",
                &time_max.to_rfc3339_opts(SecondsFormat::Secs, true),
            )
            .append_pair("singleEvents", "true")
            .append_pair("orderBy", "startTime")
            .append_pair("maxResults", "250");
        if let Some(token) = page_token {
            query.append_pair("pageToken", token);
        }
    }
    url.to_string()
}

#[derive(Deserialize)]
struct RawPage {
    #[serde(default)]
    items: Vec<RawEvent>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct RawEvent {
    id: String,
    status: Option<String>,
    summary: Option<String>,
    #[serde(rename = "eventType")]
    event_type: Option<String>,
    #[serde(rename = "recurringEventId")]
    recurring_event_id: Option<String>,
    start: Option<RawTime>,
    end: Option<RawTime>,
    #[serde(default)]
    attendees: Vec<RawAttendee>,
}

#[derive(Deserialize)]
struct RawTime {
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
}

#[derive(Deserialize)]
struct RawAttendee {
    email: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(default, rename = "self")]
    is_self: bool,
    #[serde(default)]
    resource: bool,
    #[serde(rename = "responseStatus")]
    response_status: Option<String>,
}

fn timed(time: &Option<RawTime>) -> Option<DateTime<FixedOffset>> {
    let text = time.as_ref()?.date_time.as_deref()?;
    DateTime::parse_from_rfc3339(text).ok()
}

fn to_event(raw: RawEvent) -> Option<CalendarEvent> {
    if raw.status.as_deref() == Some("cancelled") {
        return None;
    }
    // Only meetings: `default` and events made from Gmail.
    if !matches!(
        raw.event_type.as_deref(),
        None | Some("default" | "fromGmail")
    ) {
        return None;
    }
    let declined = raw
        .attendees
        .iter()
        .any(|a| a.is_self && a.response_status.as_deref() == Some("declined"));
    if declined {
        return None;
    }
    // All-day events only have `date`.
    let (start, end) = (timed(&raw.start)?, timed(&raw.end)?);
    let title = raw
        .summary
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(No title)".to_string());
    let attendees = raw
        .attendees
        .into_iter()
        .filter(|a| !a.resource)
        .filter_map(|a| {
            Some(Attendee {
                name: a.display_name.filter(|n| !n.trim().is_empty()),
                email: a.email?,
            })
        })
        .collect();
    Some(CalendarEvent {
        id: raw.id,
        title,
        start,
        end,
        attendees,
        recurring: raw.recurring_event_id.is_some(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The access token expired or was revoked: refresh it (once) and retry.
    Unauthorized,
    /// The Google Calendar API isn't enabled in the user's Cloud project.
    ApiDisabled,
    /// Refused for another reason (`reason` from Google, or the status).
    Refused(String),
}

/// What a failed `events.list` response means.
pub fn classify_api_error(status: u16, body: &str) -> ApiError {
    if status == 401 {
        return ApiError::Unauthorized;
    }
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let error = &value["error"];
    let reasons: Vec<&str> = error["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(error["details"].as_array().into_iter().flatten())
        .filter_map(|entry| entry["reason"].as_str())
        .collect();
    if reasons
        .iter()
        .any(|r| matches!(*r, "accessNotConfigured" | "SERVICE_DISABLED"))
    {
        return ApiError::ApiDisabled;
    }
    match reasons.first() {
        Some(reason) => ApiError::Refused(reason.to_string()),
        None => ApiError::Refused(format!("HTTP {status}")),
    }
}

/// What a picked event becomes in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMeeting {
    pub calendar_event_id: String,
    pub title: String,
    /// RFC 3339.
    pub scheduled_start: String,
    pub scheduled_end: String,
    /// JSON array of attendees.
    pub attendees_json: String,
}

pub fn planned_meeting(event: &CalendarEvent) -> PlannedMeeting {
    PlannedMeeting {
        calendar_event_id: event.id.clone(),
        title: event.title.clone(),
        scheduled_start: event.start.to_rfc3339_opts(SecondsFormat::Secs, true),
        scheduled_end: event.end.to_rfc3339_opts(SecondsFormat::Secs, true),
        attendees_json: serde_json::to_string(&event.attendees).unwrap_or_else(|_| "[]".into()),
    }
}

/// Read one `events.list` page. Hidden: all-day events, cancelled events, events the user
/// declined, and non-meeting types (focus time, out of office, working location, birthdays).
pub fn parse_events(body: &str) -> Result<EventsPage, String> {
    let page: RawPage = serde_json::from_str(body)
        .map_err(|_| "Google Calendar sent an unexpected reply.".to_string())?;
    Ok(EventsPage {
        events: page.items.into_iter().filter_map(to_event).collect(),
        next_page_token: page.next_page_token.filter(|t| !t.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap()
    }

    #[test]
    fn the_window_runs_from_local_midnight_for_eight_days() {
        let (min, max) = query_window(at("2026-12-03T19:45:10+05:30"));
        assert_eq!(min, at("2026-12-03T00:00:00+05:30"));
        assert_eq!(max, at("2026-12-11T00:00:00+05:30"));
        // Just after midnight still counts as today.
        let (min, _) = query_window(at("2026-12-03T00:00:01-08:00"));
        assert_eq!(min, at("2026-12-03T00:00:00-08:00"));
    }

    #[test]
    fn the_request_expands_recurring_events_in_start_order() {
        let url = url::Url::parse(&events_url(
            at("2026-12-03T00:00:00+05:30"),
            at("2026-12-11T00:00:00+05:30"),
            Some("page 2"),
        ))
        .unwrap();
        assert_eq!(url.as_str().split('?').next(), Some(EVENTS_URL));
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let get = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("timeMin"), Some("2026-12-03T00:00:00+05:30"));
        assert_eq!(get("timeMax"), Some("2026-12-11T00:00:00+05:30"));
        assert_eq!(get("singleEvents"), Some("true"));
        assert_eq!(get("orderBy"), Some("startTime"));
        assert_eq!(get("pageToken"), Some("page 2"));
        let first = events_url(at("2026-12-03T00:00:00Z"), at("2026-12-11T00:00:00Z"), None);
        assert!(!first.contains("pageToken"));
    }

    const PAGE: &str = r#"{
      "kind": "calendar#events",
      "nextPageToken": "next-1",
      "items": [
        {
          "id": "abc123_20261204T043000Z",
          "status": "confirmed",
          "summary": "Weekly sync",
          "recurringEventId": "abc123",
          "start": {"dateTime": "2026-12-04T10:00:00+05:30", "timeZone": "Asia/Kolkata"},
          "end": {"dateTime": "2026-12-04T10:30:00+05:30", "timeZone": "Asia/Kolkata"},
          "attendees": [
            {"email": "me@example.com", "self": true, "responseStatus": "accepted"},
            {"email": "sam@example.com", "displayName": "Sam Lee", "responseStatus": "needsAction"},
            {"email": "room-4@resource.example.com", "resource": true, "responseStatus": "accepted"}
          ]
        },
        {
          "id": "solo1",
          "status": "tentative",
          "start": {"dateTime": "2026-12-05T09:00:00Z"},
          "end": {"dateTime": "2026-12-05T09:45:00Z"}
        },
        {"id": "allday", "summary": "Holiday", "start": {"date": "2026-12-06"}, "end": {"date": "2026-12-07"}},
        {"id": "gone", "status": "cancelled"},
        {
          "id": "declined1", "summary": "Optional talk",
          "start": {"dateTime": "2026-12-05T11:00:00Z"}, "end": {"dateTime": "2026-12-05T12:00:00Z"},
          "attendees": [{"email": "me@example.com", "self": true, "responseStatus": "declined"}]
        },
        {
          "id": "focus1", "summary": "Focus", "eventType": "focusTime",
          "start": {"dateTime": "2026-12-05T13:00:00Z"}, "end": {"dateTime": "2026-12-05T15:00:00Z"}
        }
      ]
    }"#;

    #[test]
    fn events_are_read_and_non_meetings_hidden() {
        let page = parse_events(PAGE).unwrap();
        assert_eq!(page.next_page_token.as_deref(), Some("next-1"));
        assert_eq!(
            page.events,
            vec![
                CalendarEvent {
                    id: "abc123_20261204T043000Z".to_string(),
                    title: "Weekly sync".to_string(),
                    start: at("2026-12-04T10:00:00+05:30"),
                    end: at("2026-12-04T10:30:00+05:30"),
                    attendees: vec![
                        Attendee {
                            name: None,
                            email: "me@example.com".to_string()
                        },
                        Attendee {
                            name: Some("Sam Lee".to_string()),
                            email: "sam@example.com".to_string()
                        },
                    ],
                    recurring: true,
                },
                CalendarEvent {
                    id: "solo1".to_string(),
                    title: "(No title)".to_string(),
                    start: at("2026-12-05T09:00:00Z"),
                    end: at("2026-12-05T09:45:00Z"),
                    attendees: vec![],
                    recurring: false,
                },
            ]
        );
    }

    #[test]
    fn a_picked_event_keeps_its_title_time_and_attendees() {
        let event = parse_events(PAGE).unwrap().events.remove(0);
        let planned = planned_meeting(&event);
        assert_eq!(planned.calendar_event_id, "abc123_20261204T043000Z");
        assert_eq!(planned.title, "Weekly sync");
        assert_eq!(planned.scheduled_start, "2026-12-04T10:00:00+05:30");
        assert_eq!(planned.scheduled_end, "2026-12-04T10:30:00+05:30");
        assert_eq!(
            serde_json::from_str::<Vec<Attendee>>(&planned.attendees_json).unwrap(),
            event.attendees
        );
    }

    #[test]
    fn api_errors_are_classified() {
        assert_eq!(
            classify_api_error(401, r#"{"error":{"code":401,"status":"UNAUTHENTICATED"}}"#),
            ApiError::Unauthorized
        );
        let disabled = r#"{"error":{"code":403,"message":"Google Calendar API has not been used in project 1 before or it is disabled.","errors":[{"reason":"accessNotConfigured"}],"status":"PERMISSION_DENIED","details":[{"reason":"SERVICE_DISABLED"}]}}"#;
        assert_eq!(classify_api_error(403, disabled), ApiError::ApiDisabled);
        assert_eq!(
            classify_api_error(
                403,
                r#"{"error":{"code":403,"errors":[{"reason":"rateLimitExceeded"}]}}"#
            ),
            ApiError::Refused("rateLimitExceeded".to_string())
        );
        assert_eq!(
            classify_api_error(503, "<html>"),
            ApiError::Refused("HTTP 503".to_string())
        );
    }

    #[test]
    fn an_empty_or_broken_page_is_handled() {
        let empty = parse_events(r#"{"kind":"calendar#events"}"#).unwrap();
        assert!(empty.events.is_empty());
        assert_eq!(empty.next_page_token, None);
        assert!(parse_events("not json").is_err());
    }
}
