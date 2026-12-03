/** Pure helpers for the copilot overlay and its hotkey settings (tested in tests/lib/overlay.test.ts). */

export const OVERLAY_TABS = ['suggestions', 'script', 'transcript'] as const;
export type OverlayTab = (typeof OVERLAY_TABS)[number];

/** Mirrors `ProtectionStatus` in src-tauri/src/overlay/mod.rs. */
export type ProtectionStatus = 'excluded' | 'blacked_out' | 'visible' | 'unknown';

/** Mirrors `HotkeyStatus` in src-tauri/src/hotkeys/registry.rs. */
export type HotkeyStatus =
  | { state: 'active' }
  | { state: 'inactive' }
  | { state: 'problem'; message: string };

export interface HotkeyInfo {
  action: string;
  label: string;
  scope: 'always' | 'overlay_visible';
  accelerator: string;
  default_accelerator: string;
  status: HotkeyStatus;
}

export interface OverlaySettings {
  rect: { x: number; y: number; width: number; height: number } | null;
  opacity: number;
  font_px: number;
}

export interface OverlayState {
  visible: boolean;
  protection: ProtectionStatus;
  settings: OverlaySettings;
}

/** The tab to show after an overlay hotkey (payload of the `overlay-hotkey` event). */
export function tabAfterHotkey(current: OverlayTab, action: string): OverlayTab {
  const index = OVERLAY_TABS.indexOf(current);
  const count = OVERLAY_TABS.length;
  switch (action) {
    case 'tab_suggestions':
    case 'suggest':
    case 'open_ask':
      return 'suggestions';
    case 'tab_script':
      return 'script';
    case 'tab_transcript':
      return 'transcript';
    case 'next_tab':
      return OVERLAY_TABS[(index + 1) % count];
    case 'previous_tab':
      return OVERLAY_TABS[(index + count - 1) % count];
    default:
      return action.startsWith('script_') ? 'script' : current;
  }
}

export interface ProtectionBadge {
  label: string;
  tone: 'ok' | 'warn' | 'danger';
  /** Whether the user should be warned before sharing their screen. */
  shareSafe: boolean;
}

export function protectionBadge(status: ProtectionStatus): ProtectionBadge {
  switch (status) {
    case 'excluded':
      return { label: 'Hidden from capture', tone: 'ok', shareSafe: true };
    case 'blacked_out':
      return { label: 'Shows as a black box', tone: 'warn', shareSafe: false };
    case 'visible':
      return { label: 'VISIBLE in captures', tone: 'danger', shareSafe: false };
    default:
      return { label: 'Protection unknown', tone: 'danger', shareSafe: false };
  }
}

/** One line for the hotkey settings table. */
export function hotkeyStatusText(status: HotkeyStatus): string {
  switch (status.state) {
    case 'active':
      return 'Active';
    case 'inactive':
      return 'Active while the overlay is shown';
    case 'problem':
      return status.message;
  }
}
