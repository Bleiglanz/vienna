// Layout: ribbon 56 px; left 380 px (tree + inspector); right: map 58 % / Gantt 42 %.
import { useEffect } from 'react'
import { useStore } from './store/store'
import { clock, clockStore } from './store/clock'
import { TopRibbon } from './components/TopRibbon'
import { TourTreePane } from './components/TourTreePane'
import { Inspector } from './components/Inspector'
import { MapPane } from './map/MapPane'
import { GanttPane } from './gantt/GanttPane'
import { Toasts } from './components/Toasts'
import { AboutDialog } from './components/AboutDialog'
import { Footer } from './components/Footer'
import { useLang } from './i18n'
import { getGeometry, legKey } from './store/store'

import { countRender } from './lib/e2e'
import { useScale } from './store/scale'

export function App() {
  const boot = useStore((s) => s.boot)
  const session = useStore((s) => s.session)
  useLang((s) => s.lang) // re-render everything on language change
  countRender('app')
  useEffect(() => {
    void boot()
  }, [boot])
  // initial clock per session
  const sessionId = session?.session_id
  const initialClock = session?.initial_clock
  useEffect(() => {
    // only when another session opens — not when the same session's problem is reloaded (rush order)
    if (sessionId && initialClock != null) clock.set(initialClock)
  }, [sessionId]) // eslint-disable-line react-hooks/exhaustive-deps
  // global shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = useStore.getState()
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault()
        void s.history(e.shiftKey ? 'redo' : 'undo')
      } else if (e.key === 's' || e.key === 'S') {
        const v = s.selected?.kind === 'vehicle' ? s.selected.vehicleId : null
        if (v) s.setUi({ solo: s.ui.solo === v ? null : v })
      } else if (e.key === 'Delete' && s.selected?.kind === 'item') {
        void s.edit({ op: 'remove_item', vehicle_id: s.selected.vehicleId, index: s.selected.index })
      } else if (e.key === 'Escape') {
        s.setUi({ rushMode: false })
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
  return (
    <div className="grid h-full" style={{ gridTemplateRows: '56px minmax(0, 1fr) 20px', gridTemplateColumns: '380px minmax(0, 1fr)' }}>
      <div className="col-span-2"><TopRibbon /></div>
      <aside className="flex min-h-0 flex-col border-r" style={{ borderColor: 'var(--line)', background: 'var(--bg)' }}>
        <div className="min-h-0 flex-1"><TourTreePane /></div>
        <Inspector />
      </aside>
      <main className="grid min-h-0 min-w-0" style={{ gridTemplateRows: 'minmax(0, 58fr) minmax(0, 42fr)' }}>
        <div className="min-h-0 border-b" style={{ borderColor: 'var(--line)' }}><MapPane /></div>
        <div className="min-h-0" style={{ background: 'var(--bg)' }}><GanttPane /></div>
      </main>
      <Footer />
      <Toasts />
      <AboutDialog />
    </div>
  )
}

if (new URLSearchParams(location.search).has('e2e')) {
  const w = window as unknown as { __vienna: Record<string, unknown> }
  w.__vienna = { ...(w.__vienna ?? {}), store: useStore, clock: clockStore, clockApi: clock, geometry: getGeometry, legKey, scale: useScale }
}
