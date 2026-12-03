'use client'

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import type { TranscriptUpdate } from '@/types'
import { type LiveSegment, addLiveSegment, speakerLabel } from '@/lib/speaker'

/** Within this many pixels of the bottom counts as "following" the live transcript. */
const FOLLOW_SLACK_PX = 48

/**
 * The overlay's live transcript. Stays mounted so it keeps collecting while another tab is
 * shown; a new recording starts a fresh list. Nothing is stored here.
 */
export function TranscriptPanel({ active }: { active: boolean }) {
  const [segments, setSegments] = useState<LiveSegment[]>([])
  const containerRef = useRef<HTMLDivElement>(null)
  const followRef = useRef(true)

  useEffect(() => {
    const unlistenUpdate = listen<TranscriptUpdate>('transcript-update', event => {
      setSegments(current => addLiveSegment(current, event.payload))
    })
    const unlistenStart = listen('recording-started', () => setSegments([]))
    return () => {
      unlistenUpdate.then(fn => fn())
      unlistenStart.then(fn => fn())
    }
  }, [])

  // Keep the newest line in view unless the user scrolled up to read.
  useLayoutEffect(() => {
    const container = containerRef.current
    if (container && active && followRef.current) {
      container.scrollTop = container.scrollHeight
    }
  }, [segments, active])

  return (
    <div
      ref={containerRef}
      className={`${active ? 'block' : 'hidden'} h-full overflow-y-auto px-3 py-3 leading-relaxed`}
      onScroll={event => {
        const el = event.currentTarget
        followRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= FOLLOW_SLACK_PX
      }}
    >
      {segments.length === 0 ? (
        <p className="text-white/50">The live transcript will appear here while recording.</p>
      ) : (
        segments.map(segment => {
          const label = speakerLabel(segment.speaker)
          return (
            <p key={segment.sequence_id} className="mb-[0.5em]">
              {label && (
                <span
                  className={`mr-[0.4em] rounded px-[0.3em] text-[0.8em] font-semibold ${
                    label === 'Me' ? 'bg-sky-400/20 text-sky-200' : 'bg-amber-400/20 text-amber-200'
                  }`}
                >
                  {label}
                </span>
              )}
              {segment.text}
            </p>
          )
        })
      )}
    </div>
  )
}
