// Brand, scenario, seven KPI tiles, engine & time limit, Optimize buttons, history, language, About.
import { useEffect, useRef, useState } from 'react'
import { displayed, isEditable, useStore } from '../store/store'
import { eur, num, useLang, useT, type Key } from '../i18n'
import type { Kpis } from '../types/generated'
import { labelText } from '../lib/model'

interface TileProps {
  label: string
  value: number
  render: (v: number) => string
  base: number | undefined
  lowerIsBetter?: boolean
  sub?: string
  bad?: boolean
  muted?: boolean
  testId: string
}

/** Tween numbers over 200 ms (S8.5). */
function useTween(target: number): number {
  const [v, setV] = useState(target)
  const from = useRef(target)
  useEffect(() => {
    const start = performance.now()
    const a = from.current
    let raf = 0
    const step = (now: number) => {
      const k = Math.min(1, (now - start) / 200)
      const x = a + (target - a) * k
      setV(x)
      from.current = x
      if (k < 1) raf = requestAnimationFrame(step)
    }
    raf = requestAnimationFrame(step)
    return () => cancelAnimationFrame(raf)
  }, [target])
  return v
}

function Tile({ label, value, render, base, lowerIsBetter = true, sub, bad, muted, testId }: TileProps) {
  const v = useTween(value)
  const delta = base === undefined ? 0 : value - base
  const eq = Math.abs(delta) < 1e-6 || base === undefined
  const better = lowerIsBetter ? delta < 0 : delta > 0
  const rel = base ? delta / base : 0
  return (
    <div
      data-testid={testId}
      title={label}
      className={`flex h-[44px] min-w-0 max-w-[150px] flex-1 flex-col justify-center overflow-hidden rounded border px-1.5 ${bad ? 'pulse-bad' : ''}`}
      style={{ borderColor: bad ? '#7f1d1d' : 'var(--line)', background: 'var(--panel)' }}
    >
      <div className="flex items-center justify-between gap-2 text-[10.5px]" style={{ color: 'var(--muted)' }}>
        <span className="truncate">{label}</span>
        {!eq && (
          <span className="num rounded px-1 text-[10px]" style={{ color: better ? '#10B981' : '#F59E0B', background: better ? 'rgba(16,185,129,0.12)' : 'rgba(245,158,11,0.12)' }}>
            {delta > 0 ? '+' : '−'}
            {Math.abs(rel) >= 0.0005 && base ? `${num(Math.abs(rel) * 100, 1)}%` : num(Math.abs(delta), 0)}
          </span>
        )}
      </div>
      <div className="flex items-baseline gap-1 overflow-hidden whitespace-nowrap">
        <span className="num shrink-0 text-[13.5px] font-medium" data-value={value} style={{ color: bad ? '#fca5a5' : muted ? '#94A3B8' : 'var(--text)' }}>
          {render(v)}
        </span>
        {sub && <span className="num truncate text-[10px]" style={{ color: 'var(--muted)' }}>{sub}</span>}
      </div>
    </div>
  )
}

function Sparkline() {
  const run = useStore((s) => s.run)
  if (!run) return null
  const ticks = run.ticks
  const w = 160
  const h = 32
  if (ticks.length < 2) return <svg width={w} height={h} data-testid="sparkline" />
  const xs = ticks.map((t) => t.elapsed_ms)
  const ys = ticks.map((t) => t.best_cost)
  const x0 = Math.min(...xs)
  const x1 = Math.max(...xs, x0 + 1)
  const y0 = Math.min(...ys)
  const y1 = Math.max(...ys, y0 + 1)
  const d = ticks
    .map((t, i) => `${i ? 'L' : 'M'}${(((t.elapsed_ms - x0) / (x1 - x0)) * (w - 2) + 1).toFixed(1)},${(h - 2 - ((t.best_cost - y0) / (y1 - y0)) * (h - 4)).toFixed(1)}`)
    .join('')
  return (
    <svg width={w} height={h} data-testid="sparkline">
      <path d={d} fill="none" stroke="#38BDF8" strokeWidth={1.5} />
    </svg>
  )
}

function RunStatus() {
  const run = useStore((s) => s.run)
  const cancel = useStore((s) => s.cancelRun)
  const tr = useT()
  const [, force] = useState(0)
  useEffect(() => {
    if (!run) return
    const id = setInterval(() => force((x) => x + 1), 100)
    return () => clearInterval(id)
  }, [run])
  if (!run) return null
  const last = run.ticks[run.ticks.length - 1]
  const elapsed = run.started ? (performance.now() - run.t0) / 1000 : 0
  const frac = Math.min(1, (elapsed * 1000) / run.info.time_limit_ms)
  return (
    <div className="flex items-center gap-2" data-testid="run-status">
      {run.queued != null ? (
        <span className="text-[11.5px]" style={{ color: 'var(--warn)' }}>{tr('queued', { n: run.queued })}</span>
      ) : (
        <>
          <Sparkline />
          <div className="flex w-[118px] flex-col gap-1">
            <span className="num text-[11px]" style={{ color: 'var(--text-2)' }}>
              {last ? tr('gen', { n: num(last.generation), s: num(elapsed, 1) }) : tr('starting')}
            </span>
            <div className="h-[3px] w-full rounded" style={{ background: 'var(--line)' }}>
              <div className="h-full rounded" style={{ width: `${frac * 100}%`, background: 'var(--focus)', transition: 'width 100ms linear' }} />
            </div>
          </div>
        </>
      )}
      <button className="btn btn-danger" onClick={() => void cancel()} data-testid="stop-run">{tr('stop_run')}</button>
    </div>
  )
}

export function TopRibbon() {
  const tr = useT()
  const s = useStore()
  const { lang, setLang } = useLang()
  const d = displayed(s)
  const k: Kpis | undefined = d?.evaluated.kpis
  const base = s.state?.baseline_kpis
  const editable = isEditable(s)
  const muted = !!s.preview
  const limits = s.session?.limits
  const scenarios = useScenarios()
  if (!k || !s.session || !s.state) return <header className="h-[56px]" />
  return (
    <header className="flex h-[56px] items-center gap-2 overflow-hidden border-b px-3" style={{ borderColor: 'var(--line)', background: 'var(--bg)' }} data-testid="ribbon">
      <div className="flex w-[128px] shrink-0 flex-col leading-tight">
        <span className="text-[12px] font-semibold tracking-[0.1em]">VIENNA DISPATCH</span>
        <select
          className="sel mt-0.5 h-[20px] w-full text-[11px]"
          aria-label={tr('scenario')}
          data-testid="scenario-select"
          value={s.session.scenario.id}
          disabled={!!s.run}
          onChange={(e) => void s.loadScenario(e.target.value)}
        >
          {scenarios.map((x) => (
            <option key={x.id} value={x.id}>{lang === 'de' ? x.title.de : x.title.en}</option>
          ))}
        </select>
      </div>
      <div className="flex min-w-0 flex-1 items-center gap-1" data-testid="kpis">
        <Tile testId="kpi-cost" label={tr('kpi_cost')} value={k.total_cost} base={base?.total_cost} render={(v) => eur(v)} muted={muted} />
        <Tile testId="kpi-distance" label={`${tr('kpi_distance')} · ${tr('unit_km')}`} value={k.total_distance_m / 1000} base={base ? base.total_distance_m / 1000 : undefined} render={(v) => num(v, 1)} muted={muted} />
        <Tile testId="kpi-vehicles" label={tr('kpi_vehicles')} value={k.vehicles_used} base={base?.vehicles_used} render={(v) => `${Math.round(v)}/${k.vehicles_available}`} sub={tr('trips_n', { n: k.trip_count })} muted={muted} />
        <Tile testId="kpi-wait" label={`${tr('kpi_wait')} · ${tr('unit_min')}`} value={k.total_wait_s / 60} base={base ? base.total_wait_s / 60 : undefined} render={(v) => num(v)} muted={muted} />
        <Tile testId="kpi-breaches" label={tr('kpi_breaches')} value={k.violation_count} base={base?.violation_count} render={(v) => num(Math.round(v))} bad={k.violation_count > 0} muted={muted} />
        <Tile testId="kpi-co2" label={`${tr('kpi_co2')} · ${tr('unit_kg')}`} value={k.co2_kg} base={base?.co2_kg} render={(v) => num(v, 1)} muted={muted} />
        <Tile testId="kpi-cps" label={tr('kpi_cost_per_stop')} value={k.cost_per_stop} base={base?.cost_per_stop} render={(v) => eur(v, 2)} muted={muted} />
        {k.unassigned_count > 0 && (
          <span className="pill pill-bad h-[22px] shrink-0 text-[11.5px]" data-testid="unassigned-badge">
            {tr('unassigned')} {k.unassigned_count}
          </span>
        )}
      </div>
      {s.run ? (
        <RunStatus />
      ) : (
        <div className="flex shrink-0 items-center gap-1">
          <select className="sel w-[100px]" aria-label={tr('engine')} title={tr('engine')} data-testid="engine-select" value={s.ui.engine ?? ''} onChange={(e) => s.setUi({ engine: e.target.value })}>
            {s.session.solvers.map((x) => <option key={x.name} value={x.name}>{x.name}</option>)}
          </select>
          <select className="sel num w-[66px]" aria-label={tr('time_limit')} title={tr('time_limit')} data-testid="time-limit" value={s.ui.timeLimitMs} onChange={(e) => s.setUi({ timeLimitMs: Number(e.target.value) })}>
            {limits?.time_limits_ms.map((ms) => <option key={ms} value={ms}>{ms / 1000} s</option>)}
          </select>
          <button className="btn btn-primary px-2.5" disabled={!editable} onClick={() => void s.optimize('global')} data-testid="optimize">{tr('optimize')}</button>
          <button className="btn px-2" disabled={!editable || s.ui.ticked.length === 0} onClick={() => void s.optimize('regional')} data-testid="optimize-selected">{tr('optimize_selected')}</button>
          <button className="btn px-2" disabled={!editable} onClick={() => void s.optimize('resequence')} data-testid="resequence">{tr('resequence')}</button>
        </div>
      )}
      <div className="h-7 w-px shrink-0" style={{ background: 'var(--line)' }} />
      <div className="flex shrink-0 items-center gap-1">
        <button className="btn w-7 justify-center px-0 text-[15px]" disabled={!editable || !s.state.can_undo} onClick={() => void s.history('undo')} title={`${tr('undo')}: ${labelText(s.state.label)} (Ctrl+Z)`} aria-label={tr('undo')} data-testid="undo">↶</button>
        <button className="btn w-7 justify-center px-0 text-[15px]" disabled={!editable || !s.state.can_redo} onClick={() => void s.history('redo')} title={`${tr('redo')} (Ctrl+Shift+Z)`} aria-label={tr('redo')} data-testid="redo">↷</button>
        <button className="btn w-7 justify-center px-0 text-[14px]" disabled={!editable || s.state.seq === 0} onClick={() => void s.history('reset')} title={tr('reset')} aria-label={tr('reset')} data-testid="reset">⟲</button>
        <div className="seg ml-1" role="group" aria-label={tr('language')}>
          {(['de', 'en'] as const).map((l) => (
            <button key={l} aria-pressed={lang === l} onClick={() => setLang(l)} data-testid={`lang-${l}`}>{l.toUpperCase()}</button>
          ))}
        </div>
        <button className="btn w-7 justify-center px-0" title={tr('about' as Key)} aria-label={tr('about' as Key)} onClick={() => s.setUi({ aboutOpen: true })} data-testid="about-button">?</button>
      </div>
    </header>
  )
}

function useScenarios() {
  const [list, setList] = useState<{ id: string; title: { en: string; de: string } }[]>([])
  const session = useStore((s) => s.session)
  useEffect(() => {
    void fetch('/api/v1/scenarios').then((r) => r.json()).then(setList).catch(() => undefined)
  }, [])
  if (!list.length && session) return [session.scenario]
  return list
}
