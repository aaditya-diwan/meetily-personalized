import type { Transcript } from '@/types';
import { speakerLabel } from '@/lib/speaker';

export interface MarkdownExportInput {
  title: string;
  createdAt: string;
  transcripts: (Pick<Transcript, 'text' | 'timestamp' | 'audio_start_time'> & { speaker?: string | null })[];
}

/** `YYYY-MM-DD` from an ISO-like date string, or null when it doesn't start with one. */
function datePart(createdAt: string): string | null {
  const match = /^(\d{4}-\d{2}-\d{2})/.exec(createdAt.trim());
  return match ? match[1] : null;
}

/** Recording-relative `[MM:SS]` (or `[H:MM:SS]` past an hour); wall-clock time for legacy rows. */
function segmentTime(audioStartTime: number | undefined, timestamp: string): string {
  if (audioStartTime === undefined || !Number.isFinite(audioStartTime)) {
    return `[${timestamp}]`;
  }
  const total = Math.max(0, Math.floor(audioStartTime));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (value: number) => value.toString().padStart(2, '0');
  return hours > 0 ? `[${hours}:${pad(minutes)}:${pad(seconds)}]` : `[${pad(minutes)}:${pad(seconds)}]`;
}

export function transcriptToMarkdown({ title, createdAt, transcripts }: MarkdownExportInput): string {
  const parts = [`# ${title.trim() || 'Untitled meeting'}`];
  const date = datePart(createdAt);
  if (date) {
    parts.push(`Date: ${date}`);
  }

  const paragraphs = transcripts
    .map(segment => ({ ...segment, text: segment.text.trim() }))
    .filter(segment => segment.text.length > 0)
    .map(segment => {
      const label = speakerLabel(segment.speaker);
      const time = segmentTime(segment.audio_start_time, segment.timestamp);
      return label ? `**${time} ${label}:** ${segment.text}` : `**${time}** ${segment.text}`;
    });
  parts.push(...(paragraphs.length > 0 ? paragraphs : ['_No transcript._']));

  return `${parts.join('\n\n')}\n`;
}

/** A Windows-safe default file name for the save dialog: `<title> <YYYY-MM-DD>.md`. */
export function markdownFileName(title: string, createdAt: string): string {
  const safeTitle = title
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, '-')
    .replace(/^[\s.]+|[\s.]+$/g, '');
  const date = datePart(createdAt);
  if (!safeTitle) {
    return 'Meeting.md';
  }
  return date ? `${safeTitle} ${date}.md` : `${safeTitle}.md`;
}
