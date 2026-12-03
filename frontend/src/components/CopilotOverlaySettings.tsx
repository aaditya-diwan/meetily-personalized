'use client'

import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { RotateCcw } from 'lucide-react'
import { ClaudeCliSettings } from '@/components/ClaudeCliSettings'
import {
  type HotkeyInfo,
  type OverlayState,
  hotkeyStatusText,
  protectionBadge,
} from '@/lib/overlay'

const TONE_CLASS = {
  ok: 'text-emerald-700',
  warn: 'text-amber-700',
  danger: 'text-red-700',
} as const

function HotkeyRow({ hotkey, onChange }: { hotkey: HotkeyInfo; onChange: (list: HotkeyInfo[]) => void }) {
  const [draft, setDraft] = useState(hotkey.accelerator)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => setDraft(hotkey.accelerator), [hotkey.accelerator])

  const save = async () => {
    if (draft.trim() === hotkey.accelerator) {
      setError(null)
      return
    }
    try {
      onChange(await invoke<HotkeyInfo[]>('hotkeys_set', { action: hotkey.action, accelerator: draft }))
      setError(null)
    } catch (message) {
      setError(String(message))
    }
  }

  const reset = async () => {
    setError(null)
    onChange(await invoke<HotkeyInfo[]>('hotkeys_reset', { action: hotkey.action }))
  }

  const problem = hotkey.status.state === 'problem'
  return (
    <tr className="border-t border-gray-100 align-top">
      <td className="py-2 pr-4 text-sm text-gray-800">
        {hotkey.label}
        {hotkey.scope === 'always' && <span className="ml-2 text-xs text-gray-400">always on</span>}
      </td>
      <td className="py-2 pr-4">
        <input
          value={draft}
          onChange={event => setDraft(event.target.value)}
          onBlur={save}
          onKeyDown={event => {
            if (event.key === 'Enter') (event.target as HTMLInputElement).blur()
          }}
          className={`w-44 rounded border px-2 py-1 font-mono text-sm ${error ? 'border-red-400' : 'border-gray-300'}`}
          aria-label={`Shortcut for ${hotkey.label}`}
        />
        {error && <div className="mt-1 text-xs text-red-600">{error}</div>}
      </td>
      <td className={`py-2 pr-4 text-sm ${problem ? 'text-red-600' : 'text-gray-500'}`}>
        {hotkeyStatusText(hotkey.status)}
      </td>
      <td className="py-2">
        {hotkey.accelerator !== hotkey.default_accelerator && (
          <button
            type="button"
            onClick={reset}
            className="text-gray-400 hover:text-gray-700"
            title={`Reset to ${hotkey.default_accelerator}`}
            aria-label={`Reset ${hotkey.label}`}
          >
            <RotateCcw className="h-4 w-4" />
          </button>
        )}
      </td>
    </tr>
  )
}

export function CopilotOverlaySettings() {
  const [state, setState] = useState<OverlayState | null>(null)
  const [hotkeys, setHotkeys] = useState<HotkeyInfo[]>([])

  const refresh = useCallback(() => {
    invoke<OverlayState>('overlay_get_state').then(setState).catch(() => setState(null))
    invoke<HotkeyInfo[]>('hotkeys_list').then(setHotkeys).catch(() => setHotkeys([]))
  }, [])

  useEffect(() => {
    refresh()
    const unlisten = listen<boolean>('overlay-visibility-changed', () => refresh())
    return () => {
      unlisten.then(fn => fn())
    }
  }, [refresh])

  const badge = protectionBadge(state?.protection ?? 'unknown')
  const opacity = state?.settings.opacity ?? 0.85
  const fontPx = state?.settings.font_px ?? 15
  const problems = hotkeys.filter(hotkey => hotkey.status.state === 'problem').length

  return (
    <div className="space-y-6">
      <ClaudeCliSettings />
      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-lg font-semibold text-gray-900">Copilot overlay</h3>
            <p className={`text-sm ${TONE_CLASS[badge.tone]}`}>{badge.label}</p>
          </div>
          <button
            type="button"
            onClick={() => invoke('overlay_toggle').then(refresh)}
            className="rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700"
          >
            {state?.visible ? 'Hide overlay' : 'Show overlay'}
          </button>
        </div>

        <div className="mt-6 grid gap-6 sm:grid-cols-2">
          <label className="block text-sm text-gray-700">
            Opacity: {Math.round(opacity * 100)}%
            <input
              type="range"
              min={30}
              max={100}
              value={Math.round(opacity * 100)}
              onChange={event =>
                invoke<OverlayState['settings']>('overlay_set_opacity', { opacity: Number(event.target.value) / 100 })
                  .then(settings => setState(current => (current ? { ...current, settings } : current)))
              }
              className="mt-2 w-full"
            />
          </label>
          <label className="block text-sm text-gray-700">
            Text size: {fontPx}px
            <input
              type="range"
              min={10}
              max={32}
              value={fontPx}
              onChange={event =>
                invoke<OverlayState['settings']>('overlay_set_font_px', { fontPx: Number(event.target.value) })
                  .then(settings => setState(current => (current ? { ...current, settings } : current)))
              }
              className="mt-2 w-full"
            />
          </label>
        </div>
        <button
          type="button"
          onClick={() => invoke('overlay_reset_position')}
          className="mt-4 text-sm text-gray-600 underline hover:text-gray-900"
        >
          Move the overlay back to the top-right corner
        </button>
      </div>

      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-lg font-semibold text-gray-900">Hotkeys</h3>
            <p className="text-sm text-gray-500">
              Type a shortcut such as <span className="font-mono">Ctrl+Alt+O</span> and press Enter.
              {problems > 0 && <span className="ml-1 text-red-600">{problems} not working; see below.</span>}
            </p>
          </div>
          <button
            type="button"
            onClick={() => invoke<HotkeyInfo[]>('hotkeys_reset', {}).then(setHotkeys)}
            className="text-sm text-gray-600 underline hover:text-gray-900"
          >
            Reset all
          </button>
        </div>
        <table className="mt-4 w-full">
          <tbody>
            {hotkeys.map(hotkey => (
              <HotkeyRow key={hotkey.action} hotkey={hotkey} onChange={setHotkeys} />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}
