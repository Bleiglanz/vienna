// About this demo (S20.4).
import { useEffect, useState } from 'react'
import { useStore } from '../store/store'
import { useT } from '../i18n'
import type { Health } from '../types/generated'

export function AboutDialog() {
  const tr = useT()
  const open = useStore((s) => s.ui.aboutOpen)
  const setUi = useStore((s) => s.setUi)
  const [about, setAbout] = useState<Health['about'] | null>(null)
  useEffect(() => {
    if (open && !about) void fetch('/api/v1/health').then((r) => r.json()).then((h: Health) => setAbout(h.about)).catch(() => undefined)
  }, [open, about])
  if (!open) return null
  const sec = (title: string, body: React.ReactNode) => (
    <section className="mb-3">
      <h3 className="mb-1 text-[12px] font-semibold uppercase tracking-wider" style={{ color: 'var(--text-2)' }}>{title}</h3>
      <div className="text-[12.5px] leading-relaxed">{body}</div>
    </section>
  )
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center" style={{ background: 'rgba(6,9,17,0.7)' }} onClick={() => setUi({ aboutOpen: false })}>
      <div role="dialog" aria-modal="true" aria-label={tr('about')} data-testid="about-dialog" className="max-h-[86vh] w-[640px] overflow-y-auto rounded-md border p-5" style={{ background: 'var(--panel)', borderColor: 'var(--line)' }} onClick={(e) => e.stopPropagation()}>
        <div className="mb-3 flex items-center">
          <h2 className="text-[15px] font-semibold">{tr('about')}</h2>
          <div className="flex-1" />
          <button className="btn" onClick={() => setUi({ aboutOpen: false })}>{tr('close')}</button>
        </div>
        {sec(tr('about_what_title'), tr('about_what'))}
        {sec(tr('about_how_title'), (
          <ol className="list-decimal pl-5">
            <li>{tr('about_how_1')}</li>
            <li>{tr('about_how_2')}</li>
            <li>{tr('about_how_3')}</li>
            <li>{tr('about_how_4')}</li>
            <li>{tr('about_how_5')}</li>
          </ol>
        ))}
        {sec(tr('about_simplified_title'), tr('about_simplified'))}
        {sec(tr('about_tech_title'), tr('about_tech'))}
        {sec(tr('about_attr_title'), tr('about_attr'))}
        {(about?.author_name || about?.imprint_url) && (
          <div className="flex gap-4 text-[12px]">
            {about.author_name && (
              <span>{tr('about_author')}: {about.author_url ? <a className="underline" href={about.author_url} rel="noopener">{about.author_name}</a> : about.author_name}</span>
            )}
            {about.imprint_url && <a className="underline" href={about.imprint_url} rel="noopener">{tr('about_imprint')}</a>}
          </div>
        )}
      </div>
    </div>
  )
}
