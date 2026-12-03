'use client'

import { useMemo } from 'react'
import ReactMarkdown, { type Components, type Options } from 'react-markdown'
import rehypeHighlight from 'rehype-highlight'
import { WrapText } from 'lucide-react'
import { codeLanguage, languageLabel } from '@/lib/codeBlocks'

// Fences are coloured only when they name a language (no guessing); highlight.js's common set.
const REHYPE_PLUGINS: Options['rehypePlugins'] = [[rehypeHighlight, { detect: false }]]

/** The `class` of a `<pre>`'s `<code>` child, as rehype-highlight left it. */
function codeClassOf(node: unknown): string | undefined {
  const child = (node as { children?: { type?: string; tagName?: string; properties?: { className?: unknown } }[] })
    ?.children?.find(c => c.type === 'element' && c.tagName === 'code')
  const className = child?.properties?.className
  return Array.isArray(className) ? className.join(' ') : typeof className === 'string' ? className : undefined
}

/**
 * One copilot reply rendered as Markdown. Like the Script tab it is inert: raw HTML is skipped,
 * links don't navigate and images don't load. Fenced code gets syntax colours, a language
 * label and a wrap toggle (the choice applies to every block and is kept by the caller).
 */
export function ReplyMarkdown({
  text,
  wrapCode,
  onToggleWrap,
}: {
  text: string
  wrapCode: boolean
  onToggleWrap: () => void
}) {
  const components = useMemo<Components>(
    () => ({
      p: ({ children }) => <p className="mb-[0.6em]">{children}</p>,
      ul: ({ children }) => <ul className="mb-[0.6em] list-disc pl-[1.2em]">{children}</ul>,
      ol: ({ children }) => <ol className="mb-[0.6em] list-decimal pl-[1.4em]">{children}</ol>,
      li: ({ children }) => <li className="mb-[0.2em]">{children}</li>,
      pre: ({ node, children }) => {
        const language = codeLanguage(codeClassOf(node))
        return (
          <div className="reply-code mb-[0.6em] overflow-hidden rounded-md border border-white/10 bg-black/45">
            <div className="flex items-center justify-between border-b border-white/10 px-[0.6em] py-[0.15em] text-[0.7em] text-white/50">
              <span>{language ? languageLabel(language) : 'Code'}</span>
              <button
                type="button"
                onClick={onToggleWrap}
                aria-pressed={wrapCode}
                title={wrapCode ? 'Long lines wrap. Click to scroll sideways instead' : 'Long lines scroll sideways. Click to wrap them'}
                className={`flex items-center gap-1 rounded px-1 py-0.5 hover:bg-white/10 hover:text-white ${wrapCode ? 'text-sky-300' : ''}`}
              >
                <WrapText className="h-[1em] w-[1em]" aria-hidden />
                Wrap
              </button>
            </div>
            <pre
              className={`p-[0.6em] font-mono text-[0.85em] leading-snug ${
                wrapCode ? 'whitespace-pre-wrap [overflow-wrap:anywhere]' : 'overflow-x-auto whitespace-pre'
              }`}
            >
              {children}
            </pre>
          </div>
        )
      },
      a: ({ children }) => <span className="underline decoration-white/40">{children}</span>,
      img: ({ alt }) => <span className="italic text-white/60">{alt ? `[${alt}]` : '[image]'}</span>,
    }),
    [wrapCode, onToggleWrap],
  )

  return (
    <div className="reply-markdown">
      <ReactMarkdown skipHtml rehypePlugins={REHYPE_PLUGINS} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  )
}
