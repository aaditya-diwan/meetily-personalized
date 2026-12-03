'use client'

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import ReactMarkdown, { type Components } from 'react-markdown'
import { ListTree, Pause, Play } from 'lucide-react'
import {
  type ActiveScript,
  type ScriptSettings,
  advanceScroll,
  extractHeadings,
  manualScrollTarget,
  nextHeadingTarget,
  stepSpeed,
} from '@/lib/script'

// Scripts are user files: render them inert. Raw HTML is skipped (see `skipHtml` below),
// links don't navigate the overlay and images don't load anything.
const MARKDOWN_COMPONENTS: Components = {
  h1: ({ children }) => <h1 className="mb-[0.4em] mt-[0.9em] text-[1.5em] font-bold leading-tight">{children}</h1>,
  h2: ({ children }) => <h2 className="mb-[0.4em] mt-[0.9em] text-[1.3em] font-bold leading-tight">{children}</h2>,
  h3: ({ children }) => <h3 className="mb-[0.3em] mt-[0.8em] text-[1.15em] font-semibold">{children}</h3>,
  h4: ({ children }) => <h4 className="mb-[0.3em] mt-[0.8em] font-semibold">{children}</h4>,
  h5: ({ children }) => <h5 className="mb-[0.3em] mt-[0.8em] font-semibold">{children}</h5>,
  h6: ({ children }) => <h6 className="mb-[0.3em] mt-[0.8em] font-semibold text-white/80">{children}</h6>,
  p: ({ children }) => <p className="mb-[0.7em]">{children}</p>,
  ul: ({ children }) => <ul className="mb-[0.7em] list-disc pl-[1.2em]">{children}</ul>,
  ol: ({ children }) => <ol className="mb-[0.7em] list-decimal pl-[1.4em]">{children}</ol>,
  li: ({ children }) => <li className="mb-[0.25em]">{children}</li>,
  blockquote: ({ children }) => <blockquote className="mb-[0.7em] border-l-4 border-white/25 pl-[0.7em] text-white/80">{children}</blockquote>,
  code: ({ children }) => <code className="rounded bg-white/10 px-[0.25em] font-mono text-[0.9em]">{children}</code>,
  pre: ({ children }) => <pre className="mb-[0.7em] overflow-x-auto rounded bg-white/10 p-[0.6em] text-[0.85em]">{children}</pre>,
  hr: () => <hr className="my-[1em] border-white/20" />,
  a: ({ children }) => <span className="underline decoration-white/40">{children}</span>,
  img: ({ alt }) => <span className="italic text-white/60">{alt ? `[${alt}]` : '[image]'}</span>,
}

function headingOffsets(container: HTMLElement): number[] {
  const top = container.getBoundingClientRect().top - container.scrollTop
  return Array.from(container.querySelectorAll('h1, h2, h3, h4, h5, h6')).map(
    heading => heading.getBoundingClientRect().top - top,
  )
}

/** Run after React has rendered (a hotkey can switch to this tab in the same event). */
function afterRender(run: () => void) {
  requestAnimationFrame(() => requestAnimationFrame(run))
}

export function ScriptPanel({ active }: { active: boolean }) {
  const [settings, setSettings] = useState<ScriptSettings | null>(null)
  const [script, setScript] = useState<ActiveScript | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [playing, setPlaying] = useState(false)
  const [showHeadings, setShowHeadings] = useState(false)

  const containerRef = useRef<HTMLDivElement>(null)
  const positionRef = useRef(0)
  const lastSetRef = useRef(0)
  const speedRef = useRef(40)
  speedRef.current = settings?.speed_px_per_sec ?? 40

  const load = useCallback(async () => {
    try {
      const [nextSettings, nextScript] = await Promise.all([
        invoke<ScriptSettings>('script_get_settings'),
        invoke<ActiveScript | null>('script_get_active'),
      ])
      setSettings(nextSettings)
      setScript(current => {
        if (current?.name !== nextScript?.name || current?.content !== nextScript?.content) {
          positionRef.current = 0
          containerRef.current?.scrollTo({ top: 0 })
          setPlaying(false)
        }
        return nextScript
      })
      setError(null)
    } catch (message) {
      setScript(null)
      setError(String(message))
    }
  }, [])

  useEffect(() => {
    load()
    const unlisten = listen('script-changed', () => load())
    return () => {
      unlisten.then(fn => fn())
    }
  }, [load])

  // Leaving the tab pauses auto-scroll.
  useEffect(() => {
    if (!active) setPlaying(false)
  }, [active])

  // Auto-scroll loop: steady px/s based on real elapsed time.
  useEffect(() => {
    const container = containerRef.current
    if (!playing || !container) return
    positionRef.current = container.scrollTop
    lastSetRef.current = container.scrollTop
    let last = performance.now()
    let frame = requestAnimationFrame(function step(now) {
      // The user scrolled with the mouse: continue from there.
      if (Math.abs(container.scrollTop - lastSetRef.current) > 1) {
        positionRef.current = container.scrollTop
      }
      const max = container.scrollHeight - container.clientHeight
      positionRef.current = advanceScroll(positionRef.current, speedRef.current, now - last, max)
      last = now
      container.scrollTop = positionRef.current
      lastSetRef.current = container.scrollTop
      if (positionRef.current >= max) {
        setPlaying(false)
        return
      }
      frame = requestAnimationFrame(step)
    })
    return () => cancelAnimationFrame(frame)
  }, [playing])

  const scrollToTarget = useCallback((top: number) => {
    const container = containerRef.current
    if (!container) return
    positionRef.current = top
    container.scrollTo({ top, behavior: playing ? 'auto' : 'smooth' })
  }, [playing])

  const jumpHeading = useCallback((direction: 1 | -1) => {
    const container = containerRef.current
    if (!container) return
    const target = nextHeadingTarget(headingOffsets(container), container.scrollTop, direction)
    if (target !== null) scrollToTarget(target)
  }, [scrollToTarget])

  const changeSpeed = useCallback((direction: 1 | -1) => {
    invoke<ScriptSettings>('script_set_speed', { speedPxPerSec: stepSpeed(speedRef.current, direction) })
      .then(setSettings)
      .catch(() => undefined)
  }, [])

  // Script hotkeys (the overlay page switches to this tab for any script_* action).
  useEffect(() => {
    const unlisten = listen<string>('overlay-hotkey', event => {
      const action = event.payload
      if (!action.startsWith('script_')) return
      afterRender(() => {
        const container = containerRef.current
        if (!container) return
        const max = container.scrollHeight - container.clientHeight
        switch (action) {
          case 'script_auto_scroll':
            setPlaying(current => !current)
            break
          case 'script_speed_up':
            changeSpeed(1)
            break
          case 'script_speed_down':
            changeSpeed(-1)
            break
          case 'script_scroll_up':
            scrollToTarget(manualScrollTarget(container.scrollTop, container.clientHeight, -1, max))
            break
          case 'script_scroll_down':
            scrollToTarget(manualScrollTarget(container.scrollTop, container.clientHeight, 1, max))
            break
          case 'script_next_heading':
            jumpHeading(1)
            break
          case 'script_previous_heading':
            jumpHeading(-1)
            break
        }
      })
    })
    return () => {
      unlisten.then(fn => fn())
    }
  }, [changeSpeed, jumpHeading, scrollToTarget])

  const headings = useMemo(() => extractHeadings(script?.content ?? ''), [script?.content])

  const jumpToHeading = (index: number) => {
    const container = containerRef.current
    if (!container) return
    const offsets = headingOffsets(container)
    if (offsets[index] !== undefined) scrollToTarget(offsets[index])
    setShowHeadings(false)
  }

  return (
    <div className={`${active ? 'flex' : 'hidden'} h-full min-h-0 flex-col`}>
      {script ? (
        <>
          <div className="flex items-center gap-2 border-b border-white/10 px-3 py-1 text-[0.8em] text-white/60">
            <button
              type="button"
              onClick={() => setPlaying(current => !current)}
              className="flex items-center gap-1 rounded px-1 hover:bg-white/10 hover:text-white"
              title="Auto-scroll (Ctrl+Alt+P)"
            >
              {playing ? <Pause className="h-[1em] w-[1em]" /> : <Play className="h-[1em] w-[1em]" />}
              {settings?.speed_px_per_sec ?? 40} px/s
            </button>
            <span className="min-w-0 flex-1 truncate" title={script.name}>{script.name}</span>
            {headings.length > 0 && (
              <button
                type="button"
                onClick={() => setShowHeadings(current => !current)}
                className="flex items-center gap-1 rounded px-1 hover:bg-white/10 hover:text-white"
                title="Headings (Ctrl+Alt+PgUp / PgDn)"
              >
                <ListTree className="h-[1em] w-[1em]" />
                {headings.length}
              </button>
            )}
          </div>
          <div className="relative min-h-0 flex-1">
            {showHeadings && (
              <div className="absolute inset-x-2 top-2 z-10 max-h-[60%] overflow-y-auto rounded-lg border border-white/15 bg-black/85 p-1 text-[0.85em] shadow-xl">
                {headings.map((heading, index) => (
                  <button
                    key={index}
                    type="button"
                    onClick={() => jumpToHeading(index)}
                    className="block w-full truncate rounded px-2 py-1 text-left hover:bg-white/10"
                    style={{ paddingLeft: `${0.5 + (heading.level - 1) * 0.75}em` }}
                  >
                    {heading.text || '(untitled)'}
                  </button>
                ))}
              </div>
            )}
            <div
              ref={containerRef}
              className="h-full overflow-y-auto px-4 pt-3 leading-relaxed"
              style={{ fontSize: `${settings?.font_px ?? 28}px` }}
            >
              <ReactMarkdown skipHtml components={MARKDOWN_COMPONENTS}>
                {script.content}
              </ReactMarkdown>
              {/* Room to scroll the last lines up to the top. */}
              <div className="h-[70%]" aria-hidden />
            </div>
          </div>
        </>
      ) : (
        <p className="px-3 py-3 text-white/50">
          {error ?? 'No script loaded. Import one in Settings → Scripts.'}
        </p>
      )}
    </div>
  )
}
