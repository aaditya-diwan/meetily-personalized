/** Profiles, meeting context and scratch sessions (Meeting Copilot Phase 5). Pure, tested. */

export interface Selection {
  profile: string | null;
  files: string[];
}

export interface LibraryEntry {
  name: string;
  size_bytes: number;
}

export interface ProfileEntry extends LibraryEntry {
  title: string;
}

export interface ContextOverview {
  profiles: ProfileEntry[];
  files: LibraryEntry[];
  default_profile: string | null;
  selection: Selection;
  total_bytes: number;
  limit_bytes: number;
}

/** The selection with `file` added (at the end) or removed. */
export function toggleFile(selection: Selection, file: string): Selection {
  const files = selection.files.includes(file)
    ? selection.files.filter(existing => existing !== file)
    : [...selection.files, file];
  return { ...selection, files };
}

/** Bytes the selection would send, from the listed sizes. */
export function selectionBytes(selection: Selection, overview: Pick<ContextOverview, 'profiles' | 'files'>): number {
  const size = (entries: LibraryEntry[], name: string) => entries.find(entry => entry.name === name)?.size_bytes ?? 0;
  const profile = selection.profile ? size(overview.profiles, selection.profile) : 0;
  return selection.files.reduce((total, name) => total + size(overview.files, name), profile);
}

/** "12.5 KB of 200 KB". */
export function sizeSummary(bytes: number, limitBytes: number): string {
  const kb = (value: number) => {
    const rounded = Math.round((value / 1024) * 10) / 10;
    return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
  };
  return `${kb(bytes)} KB of ${kb(limitBytes)} KB`;
}

/** Whether a `recording-started` payload says the session is a scratch session. */
export function isScratchPayload(payload: unknown): boolean {
  return typeof payload === 'object' && payload !== null && (payload as { scratch?: unknown }).scratch === true;
}

/** A finished recording is saved to the database only if it was a real meeting. */
export function shouldSaveMeeting(isCallApi: boolean, transcriptionComplete: boolean, scratch: boolean): boolean {
  return isCallApi && transcriptionComplete && !scratch;
}

let scratchSession = false;

/** Set from each `recording-started` event; read when the recording stops. */
export function setScratchSession(value: boolean): void {
  scratchSession = value;
}

export function isScratchSession(): boolean {
  return scratchSession;
}
