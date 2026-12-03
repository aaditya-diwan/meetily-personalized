import { describe, expect, test } from 'bun:test';
import { hotkeyStatusText, protectionBadge, tabAfterHotkey } from '../../src/lib/overlay';

describe('overlay tab hotkeys', () => {
  test('direct tab hotkeys pick their tab', () => {
    expect(tabAfterHotkey('transcript', 'tab_suggestions')).toBe('suggestions');
    expect(tabAfterHotkey('suggestions', 'tab_script')).toBe('script');
    expect(tabAfterHotkey('script', 'tab_transcript')).toBe('transcript');
  });

  test('next and previous wrap around', () => {
    expect(tabAfterHotkey('suggestions', 'next_tab')).toBe('script');
    expect(tabAfterHotkey('transcript', 'next_tab')).toBe('suggestions');
    expect(tabAfterHotkey('suggestions', 'previous_tab')).toBe('transcript');
    expect(tabAfterHotkey('script', 'previous_tab')).toBe('suggestions');
  });

  test('feature hotkeys bring their tab forward; unknown actions change nothing', () => {
    expect(tabAfterHotkey('transcript', 'suggest')).toBe('suggestions');
    expect(tabAfterHotkey('transcript', 'open_ask')).toBe('suggestions');
    expect(tabAfterHotkey('suggestions', 'script_auto_scroll')).toBe('script');
    expect(tabAfterHotkey('transcript', 'script_next_heading')).toBe('script');
    expect(tabAfterHotkey('script', 'something_new')).toBe('script');
  });
});

describe('protection badge', () => {
  test('only full exclusion is safe to share', () => {
    expect(protectionBadge('excluded')).toEqual({ label: 'Hidden from capture', tone: 'ok', shareSafe: true });
    expect(protectionBadge('blacked_out')).toEqual({ label: 'Shows as a black box', tone: 'warn', shareSafe: false });
    expect(protectionBadge('visible')).toEqual({ label: 'VISIBLE in captures', tone: 'danger', shareSafe: false });
    expect(protectionBadge('unknown')).toEqual({ label: 'Protection unknown', tone: 'danger', shareSafe: false });
  });
});

describe('hotkey status text', () => {
  test('explains each state', () => {
    expect(hotkeyStatusText({ state: 'active' })).toBe('Active');
    expect(hotkeyStatusText({ state: 'inactive' })).toBe('Active while the overlay is shown');
    expect(hotkeyStatusText({ state: 'problem', message: 'Another app is already using this shortcut. Pick a different one.' }))
      .toBe('Another app is already using this shortcut. Pick a different one.');
  });
});
