'use client'

import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { CalendarDays, RefreshCw, X } from 'lucide-react'
import { toast } from 'sonner'
import {
  type CalendarEvent,
  type CalendarStatus,
  attendeeSummary,
  calendarError,
  groupByDay,
  startLabel,
  timeRange,
} from '@/lib/calendar'

/**
 * Home screen: the next meeting picked from Google Calendar, and the list of upcoming events
 * to pick it from (Meeting Copilot Phase 6). Recording saves into the picked meeting.
 */
export function CalendarBar({ isRecording }: { isRecording: boolean }) {
  const [status, setStatus] = useState<CalendarStatus | null>(null)
  const [events, setEvents] = useState<CalendarEvent[] | null>(null)
  const [error, setError] = useState<{ kind: string; message: string } | null>(null)
  const [loading, setLoading] = useState(false)
  const [open, setOpen] = useState(false)
  const popoverRef = useRef<HTMLDivElement>(null)

  const load = useCallback(() => {
    setLoading(true)
    invoke<CalendarEvent[]>('calendar_list_events')
      .then(list => {
        setEvents(list)
        setError(null)
      })
      .catch(failure => setError(calendarError(failure)))
      .finally(() => setLoading(false))
  }, [])

  useEffect(() => {
    invoke<CalendarStatus>('calendar_get_status')
      .then(next => {
        setStatus(next)
        if (next.connected) load()
      })
      .catch(() => undefined)
    const unlisten = listen<CalendarStatus>('calendar-changed', event => setStatus(event.payload))
    return () => {
      unlisten.then(fn => fn())
    }
  }, [load])

  useEffect(() => {
    if (!open) return
    const close = (event: MouseEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(event.target as Node)) setOpen(false)
    }
    document.addEventListener('mousedown', close)
    return () => document.removeEventListener('mousedown', close)
  }, [open])

  const pick = (eventId: string) => {
    invoke<CalendarStatus>('calendar_pick_event', { eventId })
      .then(next => {
        setStatus(next)
        setOpen(false)
      })
      .catch(failure => toast.error(calendarError(failure).message))
  }

  const clear = () => {
    invoke<CalendarStatus>('calendar_clear_next_meeting').then(setStatus).catch(() => undefined)
  }

  const reconnect = () => {
    invoke<CalendarStatus>('calendar_connect')
      .then(next => {
        setStatus(next)
        load()
      })
      .catch(failure => toast.error(calendarError(failure).message))
  }

  // Nothing to show until a client is configured in Settings → Calendar.
  if (!status || isRecording || (!status.configured && !status.next_meeting)) return null

  const next = status.next_meeting
  const needsReconnect = status.needs_reconnect || error?.kind === 'reconnect'
  const groups = events ? groupByDay(events, new Date()) : []

  return (
    <div className="relative flex items-center gap-2 rounded-full bg-white px-4 py-1.5 text-sm text-gray-700 shadow" ref={popoverRef}>
      <CalendarDays className="h-4 w-4 text-gray-500" />
      {needsReconnect ? (
        <>
          <span className="text-amber-700">Google Calendar access was removed.</span>
          <button
            type="button"
            onClick={reconnect}
            disabled={status.signing_in}
            className="rounded-full border border-gray-300 px-3 py-0.5 hover:bg-gray-50 disabled:opacity-50"
          >
            {status.signing_in ? 'Waiting for Google…' : 'Reconnect'}
          </button>
        </>
      ) : (
        <>
          {next ? (
            <span className="flex items-center gap-1">
              <span className="text-gray-500">Next meeting</span>
              <span className="max-w-[14rem] truncate font-medium">{next.title}</span>
              <span className="text-gray-500">{startLabel(next.start, new Date())}</span>
              <button type="button" onClick={clear} className="text-gray-400 hover:text-gray-700" aria-label="Clear the next meeting">
                <X className="h-3.5 w-3.5" />
              </button>
            </span>
          ) : (
            <span className="text-gray-500">No meeting picked</span>
          )}
          {status.connected && (
            <button type="button" onClick={() => setOpen(value => !value)} className="rounded px-1.5 py-0.5 hover:bg-gray-100">
              {next ? 'Change' : 'Pick from calendar'}
            </button>
          )}
          {!status.connected && <span className="text-xs text-gray-400">Connect in Settings → Calendar</span>}
        </>
      )}

      {open && (
        <div className="absolute bottom-full left-0 mb-2 w-96 rounded-lg border border-gray-200 bg-white p-3 shadow-lg">
          <div className="mb-2 flex items-center justify-between">
            <p className="text-xs text-gray-500">Today and the next 7 days</p>
            <button
              type="button"
              onClick={load}
              disabled={loading}
              className="text-gray-400 hover:text-gray-700 disabled:opacity-50"
              aria-label="Refresh events"
            >
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
            </button>
          </div>
          {error && <p className="mb-2 text-xs text-red-600">{error.message}</p>}
          {events && events.length === 0 && <p className="text-xs text-gray-400">No meetings in this period.</p>}
          <div className="max-h-72 space-y-3 overflow-y-auto">
            {groups.map(group => (
              <div key={group.label}>
                <p className="mb-1 text-xs font-semibold uppercase text-gray-400">{group.label}</p>
                {group.events.map(event => {
                  const people = attendeeSummary(event.attendees)
                  const picked = next?.title === event.title && next?.start === event.start
                  return (
                    <button
                      key={event.id}
                      type="button"
                      onClick={() => pick(event.id)}
                      className={`flex w-full items-baseline gap-2 rounded px-2 py-1 text-left hover:bg-gray-100 ${picked ? 'bg-blue-50' : ''}`}
                    >
                      <span className="w-24 shrink-0 text-xs text-gray-500">{timeRange(event.start, event.end)}</span>
                      <span className="flex-1 truncate">{event.title}</span>
                      {people && <span className="max-w-[8rem] truncate text-xs text-gray-400">{people}</span>}
                    </button>
                  )
                })}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
