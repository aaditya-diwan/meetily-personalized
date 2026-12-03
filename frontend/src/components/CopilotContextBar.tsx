'use client'

import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { FileText, FlaskConical } from 'lucide-react'
import { toast } from 'sonner'
import { type ContextOverview, type Selection, selectionBytes, sizeSummary, toggleFile } from '@/lib/meetingContext'

/**
 * Home screen: the profile and context files Claude gets for this meeting, plus the scratch
 * session button (Meeting Copilot Phase 5). Changing them mid-meeting restarts Claude's session.
 */
export function CopilotContextBar({
  isRecording,
  onScratchStart,
}: {
  isRecording: boolean
  onScratchStart: () => Promise<void>
}) {
  const [overview, setOverview] = useState<ContextOverview | null>(null)
  const [filesOpen, setFilesOpen] = useState(false)
  const [starting, setStarting] = useState(false)
  const popoverRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    invoke<ContextOverview>('copilot_context_get').then(setOverview).catch(() => undefined)
    const unlisteners = [
      listen<ContextOverview>('copilot-context-changed', event => setOverview(event.payload)),
      // The library may have changed in Settings → Scripts.
      listen('script-changed', () => {
        invoke<ContextOverview>('copilot_context_get').then(setOverview).catch(() => undefined)
      }),
    ]
    return () => {
      unlisteners.forEach(unlisten => unlisten.then(fn => fn()))
    }
  }, [])

  useEffect(() => {
    if (!filesOpen) return
    const close = (event: MouseEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(event.target as Node)) setFilesOpen(false)
    }
    document.addEventListener('mousedown', close)
    return () => document.removeEventListener('mousedown', close)
  }, [filesOpen])

  const select = (selection: Selection) => {
    invoke<ContextOverview>('copilot_context_select', { selection })
      .then(setOverview)
      .catch(message => toast.error(String(message)))
  }

  const scratch = async () => {
    setStarting(true)
    try {
      await onScratchStart()
    } catch (error) {
      toast.error('Could not start the scratch session', { description: String(error) })
    } finally {
      setStarting(false)
    }
  }

  if (!overview) return null
  const { selection } = overview
  const fileCount = selection.files.length

  return (
    <div className="flex items-center gap-3 rounded-full bg-white px-4 py-1.5 text-sm text-gray-700 shadow">
      <label className="flex items-center gap-1.5">
        <span className="text-gray-500">Profile</span>
        <select
          value={selection.profile ?? ''}
          onChange={event => select({ ...selection, profile: event.target.value || null })}
          className="max-w-[10rem] truncate rounded border border-gray-200 bg-white px-1 py-0.5"
        >
          <option value="">None</option>
          {overview.profiles.map(profile => (
            <option key={profile.name} value={profile.name}>
              {profile.title}
            </option>
          ))}
        </select>
      </label>

      <div className="relative" ref={popoverRef}>
        <button
          type="button"
          onClick={() => setFilesOpen(open => !open)}
          className="flex items-center gap-1 rounded px-1.5 py-0.5 hover:bg-gray-100"
          title={sizeSummary(overview.total_bytes, overview.limit_bytes)}
        >
          <FileText className="h-4 w-4 text-gray-500" />
          {fileCount === 0 ? 'No files' : `${fileCount} file${fileCount === 1 ? '' : 's'}`}
        </button>
        {filesOpen && (
          <div className="absolute bottom-full left-0 mb-2 w-72 rounded-lg border border-gray-200 bg-white p-3 shadow-lg">
            <p className="mb-2 text-xs text-gray-500">
              Context files from Settings → Scripts. {sizeSummary(overview.total_bytes, overview.limit_bytes)}
            </p>
            {overview.files.length === 0 && <p className="text-xs text-gray-400">The library is empty.</p>}
            <div className="max-h-56 space-y-1 overflow-y-auto">
              {overview.files.map(file => {
                const next = toggleFile(selection, file.name)
                const picked = selection.files.includes(file.name)
                const tooBig = !picked && selectionBytes(next, overview) > overview.limit_bytes
                return (
                  <label
                    key={file.name}
                    className={`flex items-center gap-2 text-sm ${tooBig ? 'text-gray-300' : 'text-gray-800'}`}
                    title={tooBig ? 'Over the size limit' : undefined}
                  >
                    <input type="checkbox" checked={picked} disabled={tooBig} onChange={() => select(next)} />
                    <span className="flex-1 truncate">{file.name}</span>
                    <span className="text-xs text-gray-400">{(file.size_bytes / 1024).toFixed(1)} KB</span>
                  </label>
                )
              })}
            </div>
          </div>
        )}
      </div>

      {!isRecording && (
        <button
          type="button"
          onClick={scratch}
          disabled={starting}
          className="flex items-center gap-1 rounded-full border border-gray-300 px-3 py-0.5 hover:bg-gray-50 disabled:opacity-50"
          title="Transcribe and get suggestions without saving anything"
        >
          <FlaskConical className="h-4 w-4" />
          Scratch session
        </button>
      )}
    </div>
  )
}
