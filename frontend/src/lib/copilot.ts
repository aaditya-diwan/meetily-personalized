/** Overlay-side logic for the Claude copilot (Meeting Copilot Phase 4). Pure, tested. */

export type ModelChoice = 'haiku' | 'sonnet' | 'opus';
export const MODEL_CHOICES: { value: ModelChoice; label: string }[] = [
  { value: 'haiku', label: 'Haiku' },
  { value: 'sonnet', label: 'Sonnet' },
  { value: 'opus', label: 'Opus' },
];

export type ClaudeHealth =
  | { state: 'unknown' | 'checking' | 'installed' | 'ready' | 'not_installed' | 'not_logged_in' }
  | { state: 'usage_limit'; resets_at: number | null }
  | { state: 'error'; code: string };

export type FailurePayload =
  | { kind: 'usage_limit'; resets_at: number | null }
  | { kind: 'not_installed' | 'not_logged_in' | 'crashed' }
  | { kind: 'other'; code: string };

export interface CopilotStatus {
  model: ModelChoice;
  health: ClaudeHealth;
  busy: boolean;
  /** The current recording is a scratch session: nothing is saved. */
  scratch: boolean;
}

export type ReplyEvent = { id: number; question: string } & (
  | { phase: 'started' | 'busy' }
  | { phase: 'delta' | 'done'; text: string }
  | { phase: 'failed'; failure: FailurePayload }
);

export interface Suggestion {
  id: number;
  question: string;
  text: string;
  status: 'streaming' | 'done' | 'failed';
  failure?: FailurePayload;
}

export interface SuggestionsState {
  /** Newest first, at most MAX_SUGGESTIONS. */
  items: Suggestion[];
  /** A reply arrived while another tab was showing. */
  unread: boolean;
  /** Short notice for a request that wasn't sent (busy). */
  notice: string | null;
}

export const MAX_SUGGESTIONS = 20;
export const EMPTY_SUGGESTIONS: SuggestionsState = { items: [], unread: false, notice: null };

export function applyReplyEvent(
  state: SuggestionsState,
  event: ReplyEvent,
  suggestionsTabShowing: boolean,
): SuggestionsState {
  const update = (change: (item: Suggestion) => Suggestion): SuggestionsState => {
    if (!state.items.some(item => item.id === event.id)) return state;
    return {
      ...state,
      items: state.items.map(item => (item.id === event.id ? change(item) : item)),
      unread: state.unread || (!suggestionsTabShowing && (event.phase === 'done' || event.phase === 'failed')),
    };
  };
  switch (event.phase) {
    case 'busy':
      return { ...state, notice: 'Still answering the last request.' };
    case 'started': {
      const item: Suggestion = { id: event.id, question: event.question, text: '', status: 'streaming' };
      const items = [item, ...state.items.filter(existing => existing.id !== event.id)].slice(0, MAX_SUGGESTIONS);
      return { ...state, items, notice: null };
    }
    case 'delta':
      return update(item => ({ ...item, text: item.text + event.text }));
    case 'done':
      return update(item => ({ ...item, text: event.text, status: 'done' }));
    case 'failed':
      return update(item => ({ ...item, status: 'failed', failure: event.failure }));
  }
}

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

function resetTime(resetsAt: number, now: Date): string {
  const at = new Date(resetsAt * 1000);
  const time = `${String(at.getHours()).padStart(2, '0')}:${String(at.getMinutes()).padStart(2, '0')}`;
  return at.toDateString() === now.toDateString() ? time : `${WEEKDAYS[at.getDay()]} ${time}`;
}

function usageLimitText(resetsAt: number | null, now: Date): string {
  const reset = resetsAt ? ` Resets at ${resetTime(resetsAt, now)}.` : '';
  return `Claude usage limit reached.${reset} Script and transcript keep working.`;
}

/** One line for the overlay about the CLI's state, or null when all is well. */
export function healthMessage(health: ClaudeHealth, now: Date = new Date()): { text: string; tone: 'ok' | 'warn' | 'danger' } | null {
  switch (health.state) {
    case 'ready':
    case 'installed':
    case 'unknown':
      return null;
    case 'checking':
      return { text: 'Checking Claude…', tone: 'warn' };
    case 'not_installed':
      return { text: failureMessage({ kind: 'not_installed' }, now), tone: 'danger' };
    case 'not_logged_in':
      return { text: failureMessage({ kind: 'not_logged_in' }, now), tone: 'danger' };
    case 'usage_limit':
      return { text: usageLimitText(health.resets_at, now), tone: 'danger' };
    case 'error':
      return { text: failureMessage({ kind: 'other', code: health.code }, now), tone: 'warn' };
  }
}

/** Why a request failed, in plain words. */
export function failureMessage(failure: FailurePayload, now: Date = new Date()): string {
  switch (failure.kind) {
    case 'usage_limit':
      return usageLimitText(failure.resets_at, now);
    case 'not_logged_in':
      return 'Claude is not logged in. Run `claude` in a terminal and log in.';
    case 'not_installed':
      return 'The claude command was not found. Install Claude Code and make sure it is on PATH.';
    case 'crashed':
      return 'Claude stopped unexpectedly. Press Suggest again to restart it.';
    case 'other':
      return `Claude could not answer (${failure.code}). Try again.`;
  }
}
