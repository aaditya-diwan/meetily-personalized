import { describe, expect, test } from 'bun:test';
import {
  advanceScroll,
  extractHeadings,
  manualScrollTarget,
  nextHeadingTarget,
  stepSpeed,
} from '../../src/lib/script';

describe('heading extraction', () => {
  test('finds ATX and setext headings in order with their levels', () => {
    const markdown = [
      '# Opening',
      'Some text.',
      '',
      'Problem statement',
      '=================',
      '',
      '### Detail ###',
      'Our numbers',
      '---',
      '###### Tiny',
    ].join('\n');
    expect(extractHeadings(markdown)).toEqual([
      { level: 1, text: 'Opening' },
      { level: 1, text: 'Problem statement' },
      { level: 3, text: 'Detail' },
      { level: 2, text: 'Our numbers' },
      { level: 6, text: 'Tiny' },
    ]);
  });

  test('skips fenced code, rules and lookalikes', () => {
    const markdown = [
      '```',
      '# not a heading',
      '```',
      '~~~md',
      '## also not',
      '~~~',
      '#hashtag is not a heading',
      '####### seven is too many',
      '',
      '---',
      '',
      '    # indented code',
      '## Real **bold** `code` [link](https://example.com)',
    ].join('\n');
    expect(extractHeadings(markdown)).toEqual([{ level: 2, text: 'Real bold code link' }]);
  });

  test('handles Windows line endings and empty input', () => {
    expect(extractHeadings('# A\r\ntext\r\n## B\r\n')).toEqual([
      { level: 1, text: 'A' },
      { level: 2, text: 'B' },
    ]);
    expect(extractHeadings('')).toEqual([]);
  });
});

describe('scroll maths', () => {
  test('auto-scroll advances at a steady speed and stops at the end', () => {
    expect(advanceScroll(100, 40, 200, 1000)).toBe(108);
    expect(advanceScroll(100, 40, 16, 1000)).toBeCloseTo(100.64);
    expect(advanceScroll(990, 40, 1000, 1000)).toBe(1000);
    // A long pause (window throttled) must not jump more than a quarter second.
    expect(advanceScroll(0, 40, 5000, 1000)).toBe(10);
    expect(advanceScroll(50, 40, -10, 1000)).toBe(50);
  });

  test('manual scroll moves a third of the view and stays in range', () => {
    expect(manualScrollTarget(600, 900, 1, 5000)).toBe(900);
    expect(manualScrollTarget(600, 900, -1, 5000)).toBe(300);
    expect(manualScrollTarget(100, 900, -1, 5000)).toBe(0);
    expect(manualScrollTarget(4900, 900, 1, 5000)).toBe(5000);
  });

  test('heading jumps skip the heading already at the top', () => {
    const offsets = [0, 400, 1200, 2000];
    expect(nextHeadingTarget(offsets, 0, 1)).toBe(400);
    expect(nextHeadingTarget(offsets, 400, 1)).toBe(1200);
    expect(nextHeadingTarget(offsets, 401, 1)).toBe(1200);
    expect(nextHeadingTarget(offsets, 1201, -1)).toBe(1200);
    expect(nextHeadingTarget(offsets, 1200, -1)).toBe(400);
    expect(nextHeadingTarget(offsets, 2000, 1)).toBeNull();
    expect(nextHeadingTarget(offsets, 0, -1)).toBeNull();
    expect(nextHeadingTarget([], 0, 1)).toBeNull();
  });

  test('speed steps by 10 within 10–200', () => {
    expect(stepSpeed(40, 1)).toBe(50);
    expect(stepSpeed(40, -1)).toBe(30);
    expect(stepSpeed(200, 1)).toBe(200);
    expect(stepSpeed(10, -1)).toBe(10);
    expect(stepSpeed(47, 1)).toBe(60);
  });
});
