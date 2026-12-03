'use client'

import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { type CopilotStatus, MODEL_CHOICES, healthMessage } from '@/lib/copilot'

const QUIET_STATES: Record<string, string> = {
  ready: 'Ready: logged in and answering.',
  installed: 'Installed. Login is checked when a recording starts, or with Check now.',
  unknown: 'Not checked yet.',
}

/** The `claude` CLI the copilot uses: its state, the model and a manual check. */
export function ClaudeCliSettings() {
  const [status, setStatus] = useState<CopilotStatus | null>(null)
  const [checking, setChecking] = useState(false)

  useEffect(() => {
    invoke<CopilotStatus>('copilot_get_status').then(setStatus).catch(() => undefined)
    const unlisten = listen<CopilotStatus>('copilot-status', event => setStatus(event.payload))
    return () => {
      unlisten.then(fn => fn())
    }
  }, [])

  const check = () => {
    setChecking(true)
    invoke<CopilotStatus>('copilot_check_health')
      .then(setStatus)
      .catch(() => undefined)
      .finally(() => setChecking(false))
  }

  const message = status ? healthMessage(status.health) : null
  const text = message?.text ?? (status ? QUIET_STATES[status.health.state] : 'Loading…')
  const model = MODEL_CHOICES.find(choice => choice.value === status?.model)?.label ?? 'Haiku'

  return (
    <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h3 className="text-lg font-semibold text-gray-900">Claude</h3>
          <p className={`text-sm ${message?.tone === 'danger' ? 'text-red-600' : message ? 'text-amber-700' : 'text-gray-600'}`}>
            {text}
          </p>
        </div>
        <button
          type="button"
          onClick={check}
          disabled={checking}
          className="rounded-md border border-gray-300 px-3 py-1.5 text-sm text-gray-700 hover:bg-gray-50 disabled:opacity-50"
        >
          {checking ? 'Checking…' : 'Check now'}
        </button>
      </div>
      <p className="mt-3 text-sm text-gray-500">
        Suggestions use your installed Claude Code login (model: {model}; change it in the overlay&apos;s Suggestions
        tab). Each check sends one short request. Claude runs with no tools, no MCP servers and none of your Claude
        Code settings, and keeps no session history.
      </p>
    </div>
  )
}
