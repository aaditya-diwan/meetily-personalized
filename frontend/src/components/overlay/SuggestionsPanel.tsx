'use client'

import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Loader2, Send } from 'lucide-react'
import {
  type CopilotStatus,
  EMPTY_SUGGESTIONS,
  MODEL_CHOICES,
  type ModelChoice,
  type ReplyEvent,
  type SuggestionsState,
  applyReplyEvent,
  failureMessage,
  healthMessage,
} from '@/lib/copilot'
import type { ContextOverview } from '@/lib/meetingContext'
import { WRAP_CODE_KEY, parseWrapPreference } from '@/lib/codeBlocks'
import { ReplyMarkdown } from './ReplyMarkdown'

const TONE_CLASS = { ok: 'text-emerald-300', warn: 'text-amber-300', danger: 'text-red-300' } as const

/**
 * Claude's suggestions and answers for this session (never saved), the Ask box, the model
 * picker and the CLI's health. Stays mounted so replies keep arriving on other tabs.
 */
export function SuggestionsPanel({ active, onUnreadChange }: { active: boolean; onUnreadChange: (unread: boolean) => void }) {
  const [suggestions, setSuggestions] = useState<SuggestionsState>(EMPTY_SUGGESTIONS)
  const [status, setStatus] = useState<CopilotStatus | null>(null)
  const [askOpen, setAskOpen] = useState(false)
  const [question, setQuestion] = useState('')
  const [profile, setProfile] = useState<string | null>(null)
  const [wrapCode, setWrapCode] = useState(false)
  const inputRef = useRef<HTMLInputElement>(null)
  const activeRef = useRef(active)
  activeRef.current = active
  const askOpenRef = useRef(askOpen)
  askOpenRef.current = askOpen

  useEffect(() => {
    invoke<CopilotStatus>('copilot_get_status').then(setStatus).catch(() => undefined)
    const showProfile = (overview: ContextOverview) =>
      setProfile(overview.profiles.find(p => p.name === overview.selection.profile)?.title ?? null)
    invoke<ContextOverview>('copilot_context_get').then(showProfile).catch(() => undefined)
    const unlisteners = [
      listen<ContextOverview>('copilot-context-changed', event => showProfile(event.payload)),
      listen<ReplyEvent>('copilot-reply', event => {
        setSuggestions(current => applyReplyEvent(current, event.payload, activeRef.current))
      }),
      listen<CopilotStatus>('copilot-status', event => setStatus(event.payload)),
      listen('copilot-open-ask', () => {
        setAskOpen(true)
        // Focus once React has rendered the box (the window was just activated).
        requestAnimationFrame(() => requestAnimationFrame(() => inputRef.current?.focus()))
      }),
      listen<boolean>('overlay-visibility-changed', event => {
        if (!event.payload && askOpenRef.current) {
          setAskOpen(false)
          invoke('copilot_close_ask', { restoreFocus: false }).catch(() => undefined)
        }
      }),
      // A new meeting starts a new list.
      listen('recording-started', () => setSuggestions(EMPTY_SUGGESTIONS)),
    ]
    return () => {
      unlisteners.forEach(unlisten => unlisten.then(fn => fn()))
    }
  }, [])

  // Long code lines scroll sideways unless wrapping was turned on (kept across sessions).
  useEffect(() => {
    try {
      setWrapCode(parseWrapPreference(localStorage.getItem(WRAP_CODE_KEY)))
    } catch {
      // Storage unavailable: keep the default.
    }
  }, [])
  const toggleWrap = useCallback(() => {
    setWrapCode(current => {
      try {
        localStorage.setItem(WRAP_CODE_KEY, String(!current))
      } catch {
        // Storage unavailable: the choice lasts until the overlay reloads.
      }
      return !current
    })
  }, [])

  // Opening the tab clears the badge.
  useEffect(() => {
    if (active) setSuggestions(current => (current.unread ? { ...current, unread: false } : current))
  }, [active])
  useEffect(() => onUnreadChange(suggestions.unread), [suggestions.unread, onUnreadChange])

  const closeAsk = (restoreFocus: boolean) => {
    setAskOpen(false)
    setQuestion('')
    invoke('copilot_close_ask', { restoreFocus }).catch(() => undefined)
  }

  const send = () => {
    const text = question.trim()
    setAskOpen(false)
    setQuestion('')
    invoke('copilot_ask', { question: text }).catch(() => undefined)
  }

  const setModel = (model: ModelChoice) => {
    invoke<CopilotStatus>('copilot_set_model', { model }).then(setStatus).catch(() => undefined)
  }

  const health = status ? healthMessage(status.health) : null

  return (
    <div className={`${active ? 'flex' : 'hidden'} h-full min-h-0 flex-col`}>
      <div className="flex items-center gap-1 border-b border-white/10 px-3 py-1 text-[0.75em] text-white/60">
        {MODEL_CHOICES.map(choice => (
          <button
            key={choice.value}
            type="button"
            onClick={() => setModel(choice.value)}
            className={`rounded px-1.5 py-0.5 ${
              status?.model === choice.value ? 'bg-white/15 text-white' : 'hover:bg-white/10 hover:text-white'
            }`}
            title="Used from the next request"
          >
            {choice.label}
          </button>
        ))}
        {status?.scratch && (
          <span className="rounded bg-amber-400/20 px-1.5 py-0.5 text-amber-200" title="Nothing from this session is saved">
            Scratch
          </span>
        )}
        <span className="ml-auto truncate" title={profile ? `Profile: ${profile}` : 'No profile'}>
          {status?.busy ? 'Answering…' : profile ?? 'No profile'}
        </span>
      </div>

      {health && <p className={`border-b border-white/10 px-3 py-1 text-[0.8em] ${TONE_CLASS[health.tone]}`}>{health.text}</p>}
      {suggestions.notice && <p className="px-3 pt-2 text-[0.8em] text-amber-300">{suggestions.notice}</p>}

      {askOpen && (
        <form
          className="flex items-center gap-2 border-b border-white/10 px-3 py-2"
          onSubmit={event => {
            event.preventDefault()
            send()
          }}
        >
          <input
            ref={inputRef}
            value={question}
            onChange={event => setQuestion(event.target.value)}
            onKeyDown={event => {
              if (event.key === 'Escape') {
                event.preventDefault()
                closeAsk(true)
              }
            }}
            onBlur={() => {
              if (askOpenRef.current) closeAsk(false)
            }}
            placeholder="Ask Claude… (Enter to send, Esc to close)"
            className="min-w-0 flex-1 rounded bg-white/10 px-2 py-1 text-white placeholder:text-white/40 focus:outline-none focus:ring-1 focus:ring-sky-400"
          />
          <button type="submit" className="rounded p-1 text-white/70 hover:bg-white/10 hover:text-white" aria-label="Send question">
            <Send className="h-[1em] w-[1em]" />
          </button>
        </form>
      )}

      <div className="min-h-0 flex-1 select-text overflow-y-auto px-3 py-3 leading-relaxed">
        {suggestions.items.length === 0 ? (
          <p className="text-white/50">Press Ctrl+Alt+S for your best next point, or Ctrl+Alt+A to ask a question.</p>
        ) : (
          suggestions.items.map((item, index) => (
            <div key={item.id} className={`mb-[0.9em] ${index > 0 ? 'opacity-60' : ''}`}>
              <p className="mb-[0.2em] flex items-center gap-1 text-[0.75em] uppercase tracking-wide text-white/45">
                {item.status === 'streaming' && <Loader2 className="h-[1em] w-[1em] animate-spin" aria-hidden />}
                {item.question}
              </p>
              {item.text && <ReplyMarkdown text={item.text} wrapCode={wrapCode} onToggleWrap={toggleWrap} />}
              {item.status === 'failed' && item.failure && (
                <p className="text-[0.85em] text-red-300">{failureMessage(item.failure)}</p>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  )
}
