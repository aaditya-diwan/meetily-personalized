import { describe, expect, test } from 'bun:test';
import {
  attendeeSummary,
  calendarError,
  groupByDay,
  recordingInto,
  setRecordingInto,
  startLabel,
  targetMeeting,
  timeRange,
  type CalendarEvent,
  type CalendarStatus,
} from '../../src/lib/calendar';

// Local times, so the tests don't depend on the machine's time zone.
const local = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute).toISOString();
const event = (id: string, day: number, hour: number): CalendarEvent => ({
  id,
  title: id,
  start: local(day, hour),
  end: local(day, hour, 30),
  attendees: [],
  recurring: false,
});

describe('calendar list', () => {
  test('events are grouped by local day with friendly labels', () => {
    const now = new Date(2026, 11, 3, 19, 45);
    const groups = groupByDay([event('a', 3, 9), event('b', 3, 21), event('c', 4, 8), event('d', 5, 10)], now);
    expect(groups.map(g => g.label)).toEqual(['Today', 'Tomorrow', 'Sat 5 Dec']);
    expect(groups[0].events.map(e => e.id)).toEqual(['a', 'b']);
    expect(groupByDay([], now)).toEqual([]);
  });

  test('times are shown as a local range', () => {
    expect(timeRange(local(3, 9, 5), local(3, 10, 30))).toBe('09:05–10:30');
  });

  test('attendees are summarised without the user', () => {
    const sam = { name: 'Sam Lee', email: 'sam@example.com' };
    const ana = { name: null, email: 'ana@example.com' };
    const kim = { name: 'Kim', email: 'kim@example.com' };
    expect(attendeeSummary([])).toBeNull();
    expect(attendeeSummary([ana])).toBe('ana@example.com');
    expect(attendeeSummary([ana, sam])).toBe('Sam Lee and 1 other');
    expect(attendeeSummary([ana, sam, kim])).toBe('Sam Lee and 2 others');
  });

  test('command failures give a readable message', () => {
    expect(calendarError({ kind: 'reconnect', message: 'Google Calendar access was removed.' })).toEqual({
      kind: 'reconnect',
      message: 'Google Calendar access was removed.',
    });
    expect(calendarError('boom')).toEqual({ kind: 'unknown', message: 'boom' });
    expect(calendarError(undefined)).toEqual({ kind: 'unknown', message: 'Something went wrong.' });
  });

  test('a recording goes into the picked meeting, never a scratch session', () => {
    const next = { meeting_id: 'meeting-1', title: 'Weekly sync', start: local(4, 10) };
    const status: CalendarStatus = {
      configured: true,
      client_id: 'id',
      has_client_secret: false,
      connected: true,
      needs_reconnect: false,
      signing_in: false,
      next_meeting: next,
    };
    expect(targetMeeting(status, false)).toEqual(next);
    expect(targetMeeting(status, true)).toBeNull();
    expect(targetMeeting({ ...status, next_meeting: null }, false)).toBeNull();
    expect(targetMeeting(null, false)).toBeNull();
    setRecordingInto(next);
    expect(recordingInto()).toEqual(next);
    setRecordingInto(null);
    expect(recordingInto()).toBeNull();
  });

  test('the next meeting shows its day and start time', () => {
    const now = new Date(2026, 11, 3, 19, 45);
    expect(startLabel(local(3, 21), now)).toBe('Today 21:00');
    expect(startLabel(local(4, 9, 30), now)).toBe('Tomorrow 09:30');
    expect(startLabel(local(5, 14), now)).toBe('Sat 5 Dec 14:00');
  });
});
