'use client'

import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Plus, Star, Trash2 } from 'lucide-react'
import { type ContextOverview, sizeSummary } from '@/lib/meetingContext'

/** Settings → Profiles: create, edit, delete and pick the default (Meeting Copilot Phase 5). */
export function ProfileSettings() {
  const [overview, setOverview] = useState<ContextOverview | null>(null)
  const [editing, setEditing] = useState<string | null>(null)
  const [text, setText] = useState('')
  const [savedText, setSavedText] = useState('')
  const [newName, setNewName] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null)

  const refresh = useCallback(() => {
    invoke<ContextOverview>('copilot_context_get').then(setOverview).catch(message => setError(String(message)))
  }, [])

  useEffect(() => {
    refresh()
    const unlisten = listen<ContextOverview>('copilot-context-changed', event => setOverview(event.payload))
    return () => {
      unlisten.then(fn => fn())
    }
  }, [refresh])

  const open = (name: string) => {
    setError(null)
    invoke<string>('copilot_profile_read', { name })
      .then(content => {
        setEditing(name)
        setText(content)
        setSavedText(content)
      })
      .catch(message => setError(String(message)))
  }

  const create = () => {
    invoke<ContextOverview>('copilot_profile_create', { name: newName, content: '' })
      .then(next => {
        setOverview(next)
        setNewName('')
        setError(null)
        const created = next.profiles.find(p => p.title.toLowerCase() === newName.trim().toLowerCase())
        if (created) open(created.name)
      })
      .catch(message => setError(String(message)))
  }

  const save = () => {
    if (!editing) return
    invoke<ContextOverview>('copilot_profile_save', { name: editing, content: text })
      .then(next => {
        setOverview(next)
        setSavedText(text)
        setError(null)
      })
      .catch(message => setError(String(message)))
  }

  const remove = (name: string) => {
    if (confirmDelete !== name) {
      setConfirmDelete(name)
      return
    }
    setConfirmDelete(null)
    invoke<ContextOverview>('copilot_profile_delete', { name })
      .then(next => {
        setOverview(next)
        if (editing === name) setEditing(null)
      })
      .catch(message => setError(String(message)))
  }

  const setDefault = (name: string | null) => {
    invoke<ContextOverview>('copilot_profile_set_default', { name })
      .then(setOverview)
      .catch(message => setError(String(message)))
  }

  const profiles = overview?.profiles ?? []
  const editingTitle = profiles.find(p => p.name === editing)?.title

  return (
    <div className="space-y-6">
      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <h3 className="text-lg font-semibold text-gray-900">Profiles</h3>
        <p className="text-sm text-gray-500">
          A profile tells Claude who you are and how to help: your role, your goals, how you like to speak. Pick one per
          meeting on the home screen; the default is used when a meeting starts.
        </p>

        <form
          className="mt-4 flex gap-2"
          onSubmit={event => {
            event.preventDefault()
            create()
          }}
        >
          <input
            value={newName}
            onChange={event => setNewName(event.target.value)}
            placeholder="New profile name, e.g. Sales calls"
            className="flex-1 rounded-md border border-gray-300 px-3 py-2 text-sm"
          />
          <button
            type="submit"
            disabled={!newName.trim()}
            className="flex items-center gap-2 rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700 disabled:opacity-40"
          >
            <Plus className="h-4 w-4" />
            Create
          </button>
        </form>
        {error && <p className="mt-3 text-sm text-red-600">{error}</p>}

        <div className="mt-4 divide-y divide-gray-100">
          {profiles.length === 0 && <p className="py-3 text-sm text-gray-500">No profiles yet.</p>}
          {profiles.map(profile => {
            const isDefault = overview?.default_profile === profile.name
            return (
              <div key={profile.name} className="flex items-center gap-3 py-2">
                <button
                  type="button"
                  onClick={() => setDefault(isDefault ? null : profile.name)}
                  className={isDefault ? 'text-amber-500' : 'text-gray-300 hover:text-amber-500'}
                  title={isDefault ? 'Default profile (click to clear)' : 'Make this the default'}
                  aria-label={isDefault ? `${profile.title} is the default` : `Make ${profile.title} the default`}
                >
                  <Star className="h-4 w-4" fill={isDefault ? 'currentColor' : 'none'} />
                </button>
                <button
                  type="button"
                  onClick={() => open(profile.name)}
                  className={`flex-1 truncate text-left text-sm ${editing === profile.name ? 'font-semibold text-gray-900' : 'text-gray-800 hover:underline'}`}
                >
                  {profile.title}
                </button>
                <span className="text-xs text-gray-400">{(profile.size_bytes / 1024).toFixed(1)} KB</span>
                <button
                  type="button"
                  onClick={() => remove(profile.name)}
                  onBlur={() => setConfirmDelete(current => (current === profile.name ? null : current))}
                  className={`flex items-center gap-1 rounded px-2 py-1 text-xs ${
                    confirmDelete === profile.name ? 'bg-red-600 text-white' : 'text-gray-400 hover:text-red-600'
                  }`}
                  aria-label={`Delete ${profile.title}`}
                >
                  <Trash2 className="h-4 w-4" />
                  {confirmDelete === profile.name && 'Click again to delete'}
                </button>
              </div>
            )
          })}
        </div>
      </div>

      {editing && (
        <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
          <div className="flex items-center justify-between">
            <h3 className="text-lg font-semibold text-gray-900">{editingTitle}</h3>
            <span className="text-xs text-gray-400">
              {overview && sizeSummary(new TextEncoder().encode(text).length, overview.limit_bytes)}
            </span>
          </div>
          <textarea
            value={text}
            onChange={event => setText(event.target.value)}
            rows={16}
            spellCheck
            placeholder={'Markdown. For example:\n# Who I am\nProduct manager at …\n# What I want from this meeting\n…'}
            className="mt-3 w-full rounded-md border border-gray-300 p-3 font-mono text-sm"
          />
          <div className="mt-3 flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setEditing(null)}
              className="rounded-md border border-gray-300 px-4 py-2 text-sm text-gray-700 hover:bg-gray-50"
            >
              Close
            </button>
            <button
              type="button"
              onClick={save}
              disabled={text === savedText}
              className="rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700 disabled:opacity-40"
            >
              {text === savedText ? 'Saved' : 'Save'}
            </button>
          </div>
        </div>
      )}
    </div>
  )
}
