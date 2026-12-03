'use client'

import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { type CalendarStatus, calendarError } from '@/lib/calendar'

/**
 * Settings → Calendar: the user's own Google OAuth client, connect and disconnect
 * (Meeting Copilot Phase 6). The client secret and the refresh token are kept in Windows
 * Credential Manager; the secret is never shown again once saved.
 */
export function CalendarSettings() {
  const [status, setStatus] = useState<CalendarStatus | null>(null)
  const [clientId, setClientId] = useState('')
  const [clientSecret, setClientSecret] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)

  useEffect(() => {
    invoke<CalendarStatus>('calendar_get_status')
      .then(next => {
        setStatus(next)
        setClientId(next.client_id ?? '')
      })
      .catch(failure => setError(calendarError(failure).message))
    const unlisten = listen<CalendarStatus>('calendar-changed', event => setStatus(event.payload))
    return () => {
      unlisten.then(fn => fn())
    }
  }, [])

  const save = () => {
    setError(null)
    invoke<CalendarStatus>('calendar_save_client', {
      clientId,
      // Empty keeps the stored secret; it is only replaced when something is typed.
      clientSecret: clientSecret.trim() ? clientSecret : null,
    })
      .then(next => {
        setStatus(next)
        setClientSecret('')
        setSaved(true)
        setTimeout(() => setSaved(false), 2000)
      })
      .catch(failure => setError(calendarError(failure).message))
  }

  const removeSecret = () => {
    invoke<CalendarStatus>('calendar_save_client', { clientId, clientSecret: '' })
      .then(setStatus)
      .catch(failure => setError(calendarError(failure).message))
  }

  const connect = () => {
    setError(null)
    invoke<CalendarStatus>('calendar_connect')
      .then(setStatus)
      .catch(failure => setError(calendarError(failure).message))
  }

  const disconnect = () => {
    invoke<CalendarStatus>('calendar_disconnect')
      .then(setStatus)
      .catch(failure => setError(calendarError(failure).message))
  }

  const clientChanged = clientId.trim() !== (status?.client_id ?? '')

  return (
    <div className="space-y-6">
      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <h3 className="text-lg font-semibold text-gray-900">Google Calendar</h3>
        <p className="text-sm text-gray-500">
          Read-only access to your primary calendar, so you can pick an upcoming meeting on the home screen. Uses an
          OAuth client from your own Google Cloud project; see <code>docs/GOOGLE_CALENDAR_SETUP.md</code>.
        </p>

        <div className="mt-4 space-y-3">
          <label className="block text-sm">
            <span className="text-gray-700">Client ID</span>
            <input
              value={clientId}
              onChange={event => setClientId(event.target.value)}
              placeholder="….apps.googleusercontent.com"
              spellCheck={false}
              className="mt-1 w-full rounded-md border border-gray-300 px-3 py-2 font-mono text-sm"
            />
          </label>
          <label className="block text-sm">
            <span className="text-gray-700">Client secret</span>
            <input
              type="password"
              value={clientSecret}
              onChange={event => setClientSecret(event.target.value)}
              placeholder={status?.has_client_secret ? 'Saved in Windows Credential Manager' : 'Optional'}
              autoComplete="off"
              className="mt-1 w-full rounded-md border border-gray-300 px-3 py-2 font-mono text-sm"
            />
          </label>
          {clientChanged && status?.connected && (
            <p className="text-xs text-amber-700">Saving a different client ID disconnects the current Google account.</p>
          )}
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={save}
              disabled={!clientId.trim() || (!clientChanged && !clientSecret.trim())}
              className="rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700 disabled:opacity-40"
            >
              {saved ? 'Saved' : 'Save'}
            </button>
            {status?.has_client_secret && (
              <button type="button" onClick={removeSecret} className="text-xs text-gray-500 hover:text-red-600">
                Remove saved secret
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
        <h3 className="text-lg font-semibold text-gray-900">Account</h3>
        {status?.needs_reconnect && (
          <p className="mt-2 text-sm text-amber-700">
            Google Calendar access was removed. Reconnect to see your events.
          </p>
        )}
        <p className="mt-2 text-sm text-gray-600">
          {status?.signing_in
            ? 'Finish the sign-in in your browser (this gives up after 5 minutes).'
            : status?.connected
              ? 'Connected. Events are read when you open the home screen or press refresh.'
              : 'Not connected.'}
        </p>
        <div className="mt-3 flex gap-2">
          {status?.connected ? (
            <button
              type="button"
              onClick={disconnect}
              className="rounded-md border border-gray-300 px-4 py-2 text-sm text-gray-700 hover:bg-gray-50"
            >
              Disconnect
            </button>
          ) : (
            <button
              type="button"
              onClick={connect}
              disabled={!status?.configured || status.signing_in || clientChanged}
              className="rounded-md bg-gray-900 px-4 py-2 text-sm text-white hover:bg-gray-700 disabled:opacity-40"
            >
              {status?.needs_reconnect ? 'Reconnect' : 'Connect Google Calendar'}
            </button>
          )}
        </div>
        {error && <p className="mt-3 text-sm text-red-600">{error}</p>}
      </div>
    </div>
  )
}
