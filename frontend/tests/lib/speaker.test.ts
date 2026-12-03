import { describe, expect, test } from 'bun:test';
import { addLiveSegment, parseSpeaker, speakerLabel, type LiveSegment } from '../../src/lib/speaker';

describe('speaker labels', () => {
  test('only mic and system are labels', () => {
    expect(parseSpeaker('mic')).toBe('mic');
    expect(parseSpeaker('system')).toBe('system');
    for (const value of [undefined, null, '', 'Mic', 'speaker_1', 3]) {
      expect(parseSpeaker(value)).toBeUndefined();
    }
    expect(speakerLabel('mic')).toBe('Me');
    expect(speakerLabel('system')).toBe('Others');
    expect(speakerLabel(undefined)).toBeNull();
    expect(speakerLabel('other')).toBeNull();
  });
});

describe('overlay live transcript', () => {
  const update = (sequence_id: number, audio_start_time: number, text = `t${sequence_id}`, speaker?: string) =>
    ({ sequence_id, audio_start_time, text, speaker });

  test('keeps recording order, replaces by sequence id and skips blank text', () => {
    let list: LiveSegment[] = [];
    list = addLiveSegment(list, update(2, 5, 'second', 'system'));
    list = addLiveSegment(list, update(1, 2, 'first', 'mic'));
    list = addLiveSegment(list, update(3, 9, '   '));
    list = addLiveSegment(list, update(2, 5, 'second, corrected', 'system'));
    expect(list).toEqual([
      { sequence_id: 1, audio_start_time: 2, text: 'first', speaker: 'mic' },
      { sequence_id: 2, audio_start_time: 5, text: 'second, corrected', speaker: 'system' },
    ]);
  });

  test('drops unknown labels and keeps only the newest segments', () => {
    let list: LiveSegment[] = [];
    for (let i = 0; i < 5; i++) list = addLiveSegment(list, update(i, i, `t${i}`, 'bogus'), 3);
    expect(list.map(segment => segment.sequence_id)).toEqual([2, 3, 4]);
    expect(list[0].speaker).toBeUndefined();
    expect('speaker' in list[0]).toBe(false);
  });
});
