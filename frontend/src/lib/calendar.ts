/** Google Calendar in the main window (Meeting Copilot Phase 6). Pure, tested. */

export interface Attendee {
  name: string | null;
  email: string;
}

export interface CalendarEvent {
  id: string;
  title: string;
  /** RFC 3339. */
  start: string;
  end: string;
  attendees: Attendee[];
  recurring: boolean;
}

export interface NextMeeting {
  meeting_id: string;
  title: string;
  start: string;
}

export interface CalendarStatus {
  configured: boolean;
  client_id: string | null;
  has_client_secret: boolean;
  connected: boolean;
  needs_reconnect: boolean;
  signing_in: boolean;
  next_meeting: NextMeeting | null;
}

export interface DayGroup {
  label: string;
  events: CalendarEvent[];
}

/** Events grouped by local day, labelled Today, Tomorrow or e.g. "Sat 5 Dec". */
export function groupByDay(events: CalendarEvent[], now: Date): DayGroup[] {
  const groups = new Map<number, DayGroup>();
  for (const event of events) {
    const start = new Date(event.start);
    const key = dayKey(start);
    let group = groups.get(key);
    if (!group) {
      group = { label: dayLabel(start, now), events: [] };
      groups.set(key, group);
    }
    group.events.push(event);
  }
  return [...groups.entries()].sort(([a], [b]) => a - b).map(([, group]) => group);
}

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const pad = (n: number) => String(n).padStart(2, '0');
const dayKey = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();

function dayLabel(date: Date, now: Date): string {
  const key = dayKey(date);
  if (key === dayKey(now)) return 'Today';
  if (key === dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1))) return 'Tomorrow';
  return `${WEEKDAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}`;
}
const clock = (date: Date) => `${pad(date.getHours())}:${pad(date.getMinutes())}`;

/** "10:00–10:30" in local time. */
export function timeRange(start: string, end: string): string {
  return `${clock(new Date(start))}–${clock(new Date(end))}`;
}

/** "Sam Lee and 2 others", or null with no other attendees. Names before emails. */
export function attendeeSummary(attendees: Attendee[]): string | null {
  if (attendees.length === 0) return null;
  const named = attendees.find(a => a.name) ?? attendees[0];
  const first = named.name ?? named.email;
  const others = attendees.length - 1;
  if (others === 0) return first;
  return `${first} and ${others} other${others === 1 ? '' : 's'}`;
}

/** The message from a failed calendar command (an object with `kind` and `message`, or text). */
export function calendarError(error: unknown): { kind: string; message: string } {
  if (error && typeof error === 'object' && 'message' in error) {
    const { kind, message } = error as { kind?: unknown; message?: unknown };
    return { kind: typeof kind === 'string' ? kind : 'unknown', message: String(message) };
  }
  if (typeof error === 'string' && error) return { kind: 'unknown', message: error };
  return { kind: 'unknown', message: 'Something went wrong.' };
}

/** The picked meeting a recording goes into: none for a scratch session or when none is picked. */
export function targetMeeting(status: CalendarStatus | null, scratch: boolean): NextMeeting | null {
  if (scratch || !status) return null;
  return status.next_meeting ?? null;
}

// The meeting the current recording was started into (set at start, read at stop).
let recordingIntoMeeting: NextMeeting | null = null;
export function setRecordingInto(meeting: NextMeeting | null): void {
  recordingIntoMeeting = meeting;
}
export function recordingInto(): NextMeeting | null {
  return recordingIntoMeeting;
}

/** "Today 10:00", "Tomorrow 09:30" or "Sat 5 Dec 14:00", in local time. */
export function startLabel(start: string, now: Date): string {
  const date = new Date(start);
  return `${dayLabel(date, now)} ${clock(date)}`;
}
