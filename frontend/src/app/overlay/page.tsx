'use client'

import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { EyeOff, ShieldAlert, ShieldCheck } from 'lucide-react'
import {
  OVERLAY_TABS,
  type OverlaySettings,
  type OverlayState,
  type OverlayTab,
  protectionBadge,
  tabAfterHotkey,
} from '@/lib/overlay'
import { ScriptPanel } from '@/components/overlay/ScriptPanel'
import { TranscriptPanel } from '@/components/overlay/TranscriptPanel'
import { SuggestionsPanel } from '@/components/overlay/SuggestionsPanel'

const TAB_LABELS: Record<OverlayTab, { label: string; hint: string }> = {
  suggestions: { label: 'Suggestions', hint: 'Ctrl+Alt+1' },
  script: { label: 'Script', hint: 'Ctrl+Alt+2' },
  transcript: { label: 'Transcript', hint: 'Ctrl+Alt+3' },
}


const TONE_CLASS = {
  ok: 'text-emerald-300',
  warn: 'text-amber-300',
  danger: 'text-red-400',
} as const

export default function OverlayPage() {
  const [tab, setTab] = useState<OverlayTab>('suggestions')
  const [state, setState] = useState<OverlayState | null>(null)
  const [unread, setUnread] = useState(false)

  const refresh = useCallback(() => {
    invoke<OverlayState>('overlay_get_state')
      .then(setState)
      .catch(() => setState(null))
  }, [])

  useEffect(() => {
    refresh()
    const unlisteners = [
      listen<string>('overlay-hotkey', event => {
        setTab(current => tabAfterHotkey(current, event.payload))
      }),
      listen<OverlaySettings>('overlay-settings-changed', event => {
        setState(current => (current ? { ...current, settings: event.payload } : current))
      }),
      // Re-read protection each time the overlay is shown.
      listen<boolean>('overlay-visibility-changed', () => refresh()),
    ]
    return () => {
      unlisteners.forEach(unlisten => unlisten.then(fn => fn()))
    }
  }, [refresh])

  const opacity = state?.settings.opacity ?? 0.85
  const fontPx = state?.settings.font_px ?? 15
  const badge = protectionBadge(state?.protection ?? 'unknown')
  const BadgeIcon = badge.shareSafe ? ShieldCheck : ShieldAlert

  return (
    <div className="h-screen w-screen p-1 select-none">
      <div
        className="relative flex h-full flex-col overflow-hidden rounded-xl border border-white/15 text-white shadow-2xl backdrop-blur-md"
        style={{ backgroundColor: `rgba(15, 18, 26, ${opacity})`, fontSize: `${fontPx}px` }}
      >
        {/* Header: drag handle, protection status, hide */}
        <div data-tauri-drag-region className="flex cursor-move items-center gap-2 border-b border-white/10 px-3 py-2">
          <span data-tauri-drag-region className="text-[0.8em] font-semibold uppercase tracking-wider text-white/70">
            Copilot
          </span>
          <span
            data-tauri-drag-region
            className={`ml-auto flex items-center gap-1 text-[0.75em] ${TONE_CLASS[badge.tone]}`}
            title={badge.shareSafe ? 'Screen shares and screenshots do not show this window.' : 'This window may show up in screen shares.'}
          >
            <BadgeIcon className="h-[1.1em] w-[1.1em]" aria-hidden />
            {badge.label}
          </span>
          <button
            type="button"
            onClick={() => invoke('overlay_hide')}
            className="rounded p-1 text-white/60 hover:bg-white/10 hover:text-white"
            title="Hide (Ctrl+Alt+O)"
            aria-label="Hide overlay"
          >
            <EyeOff className="h-[1.1em] w-[1.1em]" />
          </button>
        </div>

        {/* Tabs */}
        <div className="flex border-b border-white/10 text-[0.85em]" role="tablist">
          {OVERLAY_TABS.map(value => (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={tab === value}
              onClick={() => setTab(value)}
              title={TAB_LABELS[value].hint}
              className={`flex-1 px-2 py-1.5 transition-colors ${
                tab === value ? 'border-b-2 border-sky-400 text-white' : 'text-white/55 hover:text-white/85'
              }`}
            >
              {TAB_LABELS[value].label}
              {value === 'suggestions' && unread && tab !== 'suggestions' && (
                <span className="ml-1 inline-block h-[0.5em] w-[0.5em] rounded-full bg-sky-400 align-middle" aria-label="New suggestion" />
              )}
            </button>
          ))}
        </div>

        {/* Content. All panels stay mounted so replies, script hotkeys, scroll positions and
            the live transcript survive switching tabs. */}
        <div className="min-h-0 flex-1" role="tabpanel">
          <SuggestionsPanel active={tab === 'suggestions'} onUnreadChange={setUnread} />
          <ScriptPanel active={tab === 'script'} />
          <TranscriptPanel active={tab === 'transcript'} />
        </div>

        {/* Resize grip */}
        <div
          className="absolute bottom-0 right-0 h-4 w-4 cursor-se-resize"
          onMouseDown={event => {
            event.preventDefault()
            getCurrentWindow().startResizeDragging('SouthEast')
          }}
          aria-hidden
        >
          <svg viewBox="0 0 16 16" className="h-4 w-4 text-white/30">
            <path d="M15 5 5 15M15 10l-5 5" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </div>
      </div>
    </div>
  )
}
