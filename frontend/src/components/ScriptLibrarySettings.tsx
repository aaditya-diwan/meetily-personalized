'use client'

import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { FileUp, Trash2 } from 'lucide-react'
import { MAX_SPEED, MIN_SPEED, SPEED_STEP, type ScriptEntry, type ScriptSettings } from '@/lib/script'

interface ImportReport {
  imported: string[]
  failed: { file: string; message: string }[]
}

function formatSize(bytes: number): string {
  return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KB`
}

export function ScriptLibrarySettings() {
  const [scripts, setScripts] = useState<ScriptEntry[]>([])
  const [settings, setSettings] = useState<ScriptSettings | null>(null)
  const [report, setReport] = useState<ImportReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [dragging, setDragging] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null)

  const refresh = useCallback(() => {
    invoke<ScriptEntry[]>('script_list').then(setScripts).catch(message => setError(String(message)))
    invoke<ScriptSettings>('script_get_settings').then(setSettings).catch(() => undefined)
  }, [])

  const showReport = useCallback((next: ImportReport) => {
    setReport(next)
    setError(null)
    refresh()
  }, [refresh])

  useEffect(() => {
    refresh()
    const unlistenChanged = listen('script-changed', () => refresh())
    // Files dropped anywhere on the window while this tab is open.
    const unlistenDrop = getCurrentWebview().onDragDropEvent(event => {
      if (event.payload.type === 'enter' || event.payload.type === 'over') {
        setDragging(true)
      } else if (event.payload.type === 'leave') {
        setDragging(false)
      } else if (event.payload.type === 'drop') {
        setDragging(false)
        invoke<ImportReport>('script_import_paths', { paths: event.payload.paths })
          .then(showReport)
          .catch(message => setError(String(message)))
      }
    })
    return () => {
      unlistenChanged.then(fn => fn())
      unlistenDrop.then(fn => fn())
    }
  }, [refresh, showReport])

  const pick = () => {
    invoke<ImportReport>('script_import_pick').then(showReport).catch(message => setError(String(message)))
  }

  const remove = (name: string) => {
    if (confirmDelete !== name) {
      setConfirmDelete(name)
      return
    }
    setConfirmDelete(null)
    invoke('script_delete', { name }).then(refresh).catch(message => setError(String(message)))
  }

  const fontPx = settings?.font_px ?? 28
  const speed = settings?.speed_px_per_sec ?? 40

  return (
    <div className="space-y-6">
      <div
        className={`rounded-lg border bg-white p-6 shadow-sm transition-colors ${
          dragging ? 'border-blue-500 bg-blue-50' : 'border-gray-200'
        }`}
      >
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-lg font-semibold text-gray-900">Script library</h3>
            <p className="text-sm text-gray-500">
              Drop .md files here or import them. They are copied into the app, so later changes to
              the original file don&apos;t affect the library.
            </p>
          </div>
          <button
            type="button"
            onClick={pick}
            className="flex items-center gap-2 rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700"
          >
            <FileUp className="h-4 w-4" />
            Import .md
          </button>
        </div>

        {report && (report.imported.length > 0 || report.failed.length > 0) && (
          <div className="mt-4 space-y-1 text-sm">
            {report.imported.length > 0 && (
              <p className="text-emerald-700">Imported: {report.imported.join(', ')}</p>
            )}
            {report.failed.map(failure => (
              <p key={failure.file} className="text-red-600">
                {failure.file}: {failure.message}
              </p>
            ))}
          </div>
        )}
        {error && <p className="mt-4 text-sm text-red-600">{error}</p>}

        <div className="mt-4 divide-y divide-gray-100">
          {scripts.length === 0 && <p className="py-3 text-sm text-gray-500">No scripts yet.</p>}
          {scripts.map(script => (
            <div key={script.name} className="flex items-center gap-3 py-2">
              <input
                type="radio"
                name="active-script"
                checked={settings?.active === script.name}
                onChange={() => invoke<ScriptSettings>('script_set_active', { name: script.name }).then(setSettings)}
                aria-label={`Show ${script.name} in the overlay`}
              />
              <span className="flex-1 truncate text-sm text-gray-800">{script.name}</span>
              <span className="text-xs text-gray-400">{formatSize(script.size_bytes)}</span>
              <button
                type="button"
                onClick={() => remove(script.name)}
                onBlur={() => setConfirmDelete(current => (current === script.name ? null : current))}
                className={`flex items-center gap-1 rounded px-2 py-1 text-xs ${
                  confirmDelete === script.name ? 'bg-red-600 text-white' : 'text-gray-400 hover:text-red-600'
                }`}
                aria-label={`Delete ${script.name}`}
              >
                <Trash2 className="h-4 w-4" />
                {confirmDelete === script.name && 'Click again to delete'}
              </button>
            </div>
          ))}
        </div>
        {settings?.active && (
          <button
            type="button"
            onClick={() => invoke<ScriptSettings>('script_set_active', { name: null }).then(setSettings)}
            className="mt-2 text-sm text-gray-600 underline hover:text-gray-900"
          >
            Clear the overlay&apos;s script
          </button>
        )}
      </div>

      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <h3 className="text-lg font-semibold text-gray-900">Reading</h3>
        <div className="mt-4 grid gap-6 sm:grid-cols-2">
          <label className="block text-sm text-gray-700">
            Script text size: {fontPx}px
            <input
              type="range"
              min={16}
              max={48}
              value={fontPx}
              onChange={event =>
                invoke<ScriptSettings>('script_set_font_px', { fontPx: Number(event.target.value) }).then(setSettings)
              }
              className="mt-2 w-full"
            />
          </label>
          <label className="block text-sm text-gray-700">
            Auto-scroll speed: {speed} px/s
            <input
              type="range"
              min={MIN_SPEED}
              max={MAX_SPEED}
              step={SPEED_STEP}
              value={speed}
              onChange={event =>
                invoke<ScriptSettings>('script_set_speed', { speedPxPerSec: Number(event.target.value) }).then(setSettings)
              }
              className="mt-2 w-full"
            />
          </label>
        </div>
        <p className="mt-4 text-sm text-gray-500">
          In the overlay: Ctrl+Alt+P starts or pauses auto-scroll, Ctrl+Alt+= / Ctrl+Alt+- change the speed,
          Ctrl+Alt+↑ / ↓ scroll, Ctrl+Alt+PgDn / PgUp jump between headings.
        </p>
      </div>
    </div>
  )
}
