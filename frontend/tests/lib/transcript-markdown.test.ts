import { describe, expect, test } from 'bun:test';
import { markdownFileName, transcriptToMarkdown } from '../../src/lib/transcriptMarkdown';

const segment = (text: string, audio_start_time?: number, timestamp = '14:30:05') =>
  ({ id: text, text, timestamp, audio_start_time });

describe('transcript markdown export', () => {
  test('renders a title, the meeting date and one timestamped paragraph per segment', () => {
    const markdown = transcriptToMarkdown({
      title: 'Weekly sync',
      createdAt: '2026-11-30T09:15:00Z',
      transcripts: [segment('Hello everyone.', 5.4), segment('Next item.', 3725)],
    });
    expect(markdown).toBe(
      '# Weekly sync\n\n' +
      'Date: 2026-11-30\n\n' +
      '**[00:05]** Hello everyone.\n\n' +
      '**[1:02:05]** Next item.\n',
    );
  });

  test('falls back to the wall-clock timestamp and skips empty segments', () => {
    const markdown = transcriptToMarkdown({
      title: 'Call',
      createdAt: 'not a date',
      transcripts: [segment('  Legacy row.  ', undefined, '14:30:05'), segment('   ', 2)],
    });
    expect(markdown).toBe('# Call\n\n**[14:30:05]** Legacy row.\n');
  });

  test('labels each turn Me or Others when the speaker is known', () => {
    const markdown = transcriptToMarkdown({
      title: 'Call',
      createdAt: '2026-12-03',
      transcripts: [
        { ...segment('My question.', 1), speaker: 'mic' },
        { ...segment('Their answer.', 4), speaker: 'system' },
        { ...segment('Old row.', 9), speaker: undefined },
      ],
    });
    expect(markdown).toBe(
      '# Call\n\nDate: 2026-12-03\n\n' +
      '**[00:01] Me:** My question.\n\n' +
      '**[00:04] Others:** Their answer.\n\n' +
      '**[00:09]** Old row.\n',
    );
  });

  test('says so when there is no transcript', () => {
    expect(transcriptToMarkdown({ title: '', createdAt: '2026-11-30', transcripts: [] }))
      .toBe('# Untitled meeting\n\nDate: 2026-11-30\n\n_No transcript._\n');
  });

  test('file names are safe on Windows and end in .md', () => {
    expect(markdownFileName('Q4: plan / review?', '2026-11-30T09:15:00Z')).toBe('Q4- plan - review- 2026-11-30.md');
    expect(markdownFileName('  ...  ', 'not a date')).toBe('Meeting.md');
    expect(markdownFileName('CON', '2026-11-30')).toBe('CON 2026-11-30.md');
  });
});
