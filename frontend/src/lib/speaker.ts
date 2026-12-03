/** "Me" / "Others" labels (Meeting Copilot Phase 3). Stored as the `speaker` column values. */
export type Speaker = 'mic' | 'system';

/** Only the two known values are labels; anything else (old rows, bad input) is none. */
export function parseSpeaker(value: unknown): Speaker | undefined {
  return value === 'mic' || value === 'system' ? value : undefined;
}

export function speakerLabel(value: unknown): 'Me' | 'Others' | null {
  const speaker = parseSpeaker(value);
  return speaker === 'mic' ? 'Me' : speaker === 'system' ? 'Others' : null;
}

/** One line of the overlay's live transcript. */
export interface LiveSegment {
  sequence_id: number;
  text: string;
  audio_start_time: number;
  speaker?: Speaker;
}

export const MAX_LIVE_SEGMENTS = 200;

/**
 * Add a `transcript-update` to the overlay's list: replaces a segment with the same
 * sequence id, keeps recording order, skips blank text, keeps only the newest `max`.
 */
export function addLiveSegment(
  list: LiveSegment[],
  update: { sequence_id: number; text: string; audio_start_time: number; speaker?: unknown },
  max: number = MAX_LIVE_SEGMENTS,
): LiveSegment[] {
  const text = update.text.trim();
  if (!text) return list;
  const speaker = parseSpeaker(update.speaker);
  const segment: LiveSegment = {
    sequence_id: update.sequence_id,
    text,
    audio_start_time: update.audio_start_time,
    ...(speaker ? { speaker } : {}),
  };
  const next = list.filter(existing => existing.sequence_id !== update.sequence_id);
  next.push(segment);
  next.sort((a, b) => a.audio_start_time - b.audio_start_time || a.sequence_id - b.sequence_id);
  return next.length > max ? next.slice(next.length - max) : next;
}
