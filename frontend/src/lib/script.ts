/** Pure helpers for the overlay's Script tab (tested in tests/lib/script.test.ts). */

/** Mirrors `ScriptSettings` in src-tauri/src/script/library.rs. */
export interface ScriptSettings {
  active: string | null;
  font_px: number;
  speed_px_per_sec: number;
}

export interface ScriptEntry {
  name: string;
  size_bytes: number;
}

export interface ActiveScript {
  name: string;
  content: string;
}

export const MIN_SPEED = 10;
export const MAX_SPEED = 200;
export const SPEED_STEP = 10;

export interface ScriptHeading {
  level: number;
  text: string;
}

/**
 * Headings in document order, matching the order react-markdown renders `h1`–`h6`.
 * ATX (`## Title`) and setext (`Title` underlined with `===` / `---`) headings; fenced code
 * is skipped. Inline markup is reduced to plain text for the jump list.
 */
export function extractHeadings(markdown: string): ScriptHeading[] {
  const headings: ScriptHeading[] = [];
  let fence: { char: string; length: number } | null = null;
  let paragraph: string[] = [];

  for (const rawLine of markdown.split(/\r?\n/)) {
    // Headings inside block quotes still render as h1–h6.
    const line = rawLine.replace(/^( {0,3}> ?)+/, '');

    if (fence) {
      const close = /^ {0,3}(`{3,}|~{3,})\s*$/.exec(line);
      if (close && close[1][0] === fence.char && close[1].length >= fence.length) {
        fence = null;
      }
      continue;
    }
    const open = /^ {0,3}(`{3,}|~{3,})/.exec(line);
    if (open) {
      fence = { char: open[1][0], length: open[1].length };
      paragraph = [];
      continue;
    }
    if (line.trim() === '') {
      paragraph = [];
      continue;
    }
    if (paragraph.length === 0 && /^( {4}|\t)/.test(line)) {
      continue; // indented code
    }
    const atx = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/.exec(line);
    if (atx) {
      headings.push({ level: atx[1].length, text: plainText(atx[2] ?? '') });
      paragraph = [];
      continue;
    }
    const setext = /^ {0,3}(=+|-+)[ \t]*$/.exec(line);
    if (setext && paragraph.length > 0) {
      headings.push({ level: setext[1][0] === '=' ? 1 : 2, text: plainText(paragraph.join(' ')) });
      paragraph = [];
      continue;
    }
    paragraph.push(line.trim());
  }
  return headings;
}

function plainText(inline: string): string {
  return inline
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/`([^`]*)`/g, '$1')
    .replace(/(\*\*|__)(.+?)\1/g, '$2')
    .replace(/(\*|_)(.+?)\1/g, '$2')
    .replace(/\s+/g, ' ')
    .trim();
}

/** Next auto-scroll position: `speed` px/s for `elapsedMs`, never past `maxScroll`. */
export function advanceScroll(position: number, speed: number, elapsedMs: number, maxScroll: number): number {
  const elapsed = Math.min(Math.max(elapsedMs, 0), MAX_FRAME_MS);
  return Math.min(position + (speed * elapsed) / 1000, maxScroll);
}

/** Longest step one frame may take, so a throttled window doesn't jump ahead. */
const MAX_FRAME_MS = 250;

/** Where a manual scroll hotkey goes: a third of the visible height up or down. */
export function manualScrollTarget(scrollTop: number, viewHeight: number, direction: 1 | -1, maxScroll: number): number {
  return Math.min(Math.max(scrollTop + (direction * viewHeight) / 3, 0), maxScroll);
}

/**
 * Offset of the next (`direction` 1) or previous (-1) heading relative to `scrollTop`,
 * or null if there is none. `offsets` are the headings' tops, in scroll coordinates.
 */
export function nextHeadingTarget(offsets: number[], scrollTop: number, direction: 1 | -1): number | null {
  // Half a pixel of slack: after a jump, scrollTop can land a fraction off the heading.
  const slack = 0.5;
  if (direction === 1) {
    return offsets.find(offset => offset > scrollTop + slack) ?? null;
  }
  const earlier = offsets.filter(offset => offset < scrollTop - slack);
  return earlier.length > 0 ? earlier[earlier.length - 1] : null;
}

/** Speed after a speed-up (1) or speed-down (-1) hotkey. */
export function stepSpeed(speed: number, direction: 1 | -1): number {
  const clamp = (value: number) => Math.min(Math.max(value, MIN_SPEED), MAX_SPEED);
  const snapped = clamp(Math.round(speed / SPEED_STEP) * SPEED_STEP);
  return clamp(snapped + direction * SPEED_STEP);
}
