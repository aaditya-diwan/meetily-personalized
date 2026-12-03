import { describe, expect, test } from 'bun:test';
import {
  EMPTY_SUGGESTIONS,
  MAX_SUGGESTIONS,
  applyReplyEvent,
  failureMessage,
  healthMessage,
  type ReplyEvent,
  type SuggestionsState,
} from '../../src/lib/copilot';

const SUGGEST = 'What is my best next point to say right now?';

function play(events: ReplyEvent[], showing = true, start: SuggestionsState = EMPTY_SUGGESTIONS) {
  return events.reduce((state, event) => applyReplyEvent(state, event, showing), start);
}

describe('suggestions list', () => {
  test('a reply streams into a new item, newest first', () => {
    const state = play([
      { id: 1, question: SUGGEST, phase: 'started' },
      { id: 1, question: SUGGEST, phase: 'delta', text: 'Say we ' },
      { id: 1, question: SUGGEST, phase: 'delta', text: 'ship Friday.' },
      { id: 2, question: 'How do I close?', phase: 'started' },
      { id: 1, question: SUGGEST, phase: 'done', text: 'Say we ship Friday.\n- Tested' },
    ]);
    expect(state.items.map(item => item.id)).toEqual([2, 1]);
    expect(state.items[1]).toEqual({ id: 1, question: SUGGEST, text: 'Say we ship Friday.\n- Tested', status: 'done' });
    expect(state.items[0].status).toBe('streaming');
    expect(state.unread).toBe(false);
  });

  test('failures are kept on the item and busy requests only leave a notice', () => {
    const state = play([
      { id: 1, question: SUGGEST, phase: 'started' },
      { id: 1, question: SUGGEST, phase: 'failed', failure: { kind: 'usage_limit', resets_at: null } },
      { id: 2, question: SUGGEST, phase: 'busy' },
    ]);
    expect(state.items).toHaveLength(1);
    expect(state.items[0].status).toBe('failed');
    expect(state.items[0].failure).toEqual({ kind: 'usage_limit', resets_at: null });
    expect(state.notice).toBe('Still answering the last request.');
    // The next real reply clears the notice.
    expect(applyReplyEvent(state, { id: 3, question: SUGGEST, phase: 'started' }, true).notice).toBeNull();
  });

  test('replies while another tab shows set the badge; only the newest are kept', () => {
    let state = play([{ id: 1, question: SUGGEST, phase: 'started' }], false);
    expect(state.unread).toBe(false);
    state = applyReplyEvent(state, { id: 1, question: SUGGEST, phase: 'done', text: 'x' }, false);
    expect(state.unread).toBe(true);

    const many: ReplyEvent[] = [];
    for (let id = 0; id < MAX_SUGGESTIONS + 5; id++) many.push({ id, question: SUGGEST, phase: 'started' });
    const capped = play(many);
    expect(capped.items).toHaveLength(MAX_SUGGESTIONS);
    expect(capped.items[0].id).toBe(MAX_SUGGESTIONS + 4);
    // A late delta for a dropped item is ignored.
    expect(applyReplyEvent(capped, { id: 0, question: SUGGEST, phase: 'delta', text: 'late' }, true)).toEqual(capped);
  });
});

describe('notices', () => {
  const now = new Date('2026-12-03T14:00:00');
  const at = (time: string) => Math.floor(new Date(`2026-12-03T${time}`).getTime() / 1000);

  test('usage limits say when they reset', () => {
    expect(failureMessage({ kind: 'usage_limit', resets_at: at('17:30:00') }, now)).toBe(
      'Claude usage limit reached. Resets at 17:30. Script and transcript keep working.',
    );
    expect(failureMessage({ kind: 'usage_limit', resets_at: null }, now)).toBe(
      'Claude usage limit reached. Script and transcript keep working.',
    );
  });

  test('other failures are explained in plain words', () => {
    expect(failureMessage({ kind: 'not_logged_in' }, now)).toBe('Claude is not logged in. Run `claude` in a terminal and log in.');
    expect(failureMessage({ kind: 'not_installed' }, now)).toBe('The claude command was not found. Install Claude Code and make sure it is on PATH.');
    expect(failureMessage({ kind: 'crashed' }, now)).toBe('Claude stopped unexpectedly. Press Suggest again to restart it.');
    expect(failureMessage({ kind: 'other', code: 'overloaded' }, now)).toBe('Claude could not answer (overloaded). Try again.');
  });

  test('health shows only when something needs attention', () => {
    expect(healthMessage({ state: 'ready' }, now)).toBeNull();
    expect(healthMessage({ state: 'installed' }, now)).toBeNull();
    expect(healthMessage({ state: 'unknown' }, now)).toBeNull();
    expect(healthMessage({ state: 'checking' }, now)).toEqual({ text: 'Checking Claude…', tone: 'warn' });
    expect(healthMessage({ state: 'not_logged_in' }, now)?.tone).toBe('danger');
    expect(healthMessage({ state: 'usage_limit', resets_at: at('17:30:00') }, now)).toEqual({
      text: 'Claude usage limit reached. Resets at 17:30. Script and transcript keep working.',
      tone: 'danger',
    });
    expect(healthMessage({ state: 'error', code: 'overloaded' }, now)).toEqual({
      text: 'Claude could not answer (overloaded). Try again.',
      tone: 'warn',
    });
  });
});
