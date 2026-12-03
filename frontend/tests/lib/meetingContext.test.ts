import { describe, expect, test } from 'bun:test';
import {
  isScratchPayload,
  selectionBytes,
  shouldSaveMeeting,
  sizeSummary,
  toggleFile,
} from '../../src/lib/meetingContext';

const overview = {
  profiles: [{ name: 'Sales.md', title: 'Sales', size_bytes: 2048 }],
  files: [
    { name: 'a.md', size_bytes: 10240 },
    { name: 'b.md', size_bytes: 512 },
  ],
};

describe('meeting context', () => {
  test('files are added at the end and removed again', () => {
    const start = { profile: 'Sales.md', files: ['b.md'] };
    expect(toggleFile(start, 'a.md')).toEqual({ profile: 'Sales.md', files: ['b.md', 'a.md'] });
    expect(toggleFile(start, 'b.md')).toEqual({ profile: 'Sales.md', files: [] });
    expect(start.files).toEqual(['b.md']);
  });

  test('the size counts the profile and the picked files', () => {
    expect(selectionBytes({ profile: 'Sales.md', files: ['a.md', 'b.md'] }, overview)).toBe(2048 + 10240 + 512);
    expect(selectionBytes({ profile: null, files: ['missing.md'] }, overview)).toBe(0);
    expect(sizeSummary(12800, 204800)).toBe('12.5 KB of 200 KB');
    expect(sizeSummary(0, 204800)).toBe('0 KB of 200 KB');
  });
});

describe('scratch sessions', () => {
  test('the start event says whether the session is scratch', () => {
    expect(isScratchPayload({ message: 'started', scratch: true })).toBe(true);
    expect(isScratchPayload({ message: 'started', scratch: false })).toBe(false);
    expect(isScratchPayload({ message: 'started' })).toBe(false);
    expect(isScratchPayload(null)).toBe(false);
    expect(isScratchPayload('scratch')).toBe(false);
  });

  test('a scratch session is never saved', () => {
    expect(shouldSaveMeeting(true, true, false)).toBe(true);
    expect(shouldSaveMeeting(true, true, true)).toBe(false);
    expect(shouldSaveMeeting(false, true, false)).toBe(false);
    expect(shouldSaveMeeting(true, false, false)).toBe(false);
  });
});
