// Gantt: one lane per vehicle on the shared x-scale, scrubber + playhead, freeze, zoom/pan, block drag.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { displayed, isEditable, useStore } from '../store/store'
import { clock, clockStore, SPEEDS } from '../store/clock'
import { toT, toX, useScale } from '../store/scale'
import { C, vehicleColor } from '../lib/colors'
import { hhmm, hhmmss } from '../lib/time'
import { t, useT } from '../i18n'
import { violationText } from '../lib/model'
import { indexAtTime, isNoop, moveOp, precheck, type Source, type Target } from '../lib/moves'
import { countRender } from '../lib/e2e'
import type { Activity, EvaluatedRoute, RouteItem } from '../types/generated'

const LABEL_W = 64
const AXIS_H = 20
const STRIP_H = 24
const SCRUB_H = 28

interface DragState {
  from: Source
  item: RouteItem
  dur: number
  x: number
  y: number
  started: boolean
  target: Target | null
  markerT: number | null
  laneIdx: number | null
}

function useSize<T extends HTMLElement>(): [React.RefObject<T | null>, { w: number; h: number }] {
  const ref = useRef<T>(null)
  const [size, setSize] = useState({ w: 800, h: 300 })
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }))
    ro.observe(el)
    setSize({ w: el.clientWidth, h: el.clientHeight })
    return () => ro.disconnect()
  }, [])
  return [ref, size]
}

function Scrubber({ width }: { width: number }) {
  const tr = useT()
  const s = useStore()
  const readout = useRef<HTMLSpanElement>(null)
  const playBtn = useRef<HTMLButtonElement>(null)
  const [menu, setMenu] = useState(false)
  const [speed, setSpeed] = useState(clockStore.getState().speed)
  const [clk, setClk] = useState(clockStore.getState().clock)
  useEffect(() => {
    let lastMinute = -1
    return clockStore.subscribe((c) => {
      if (readout.current) readout.current.textContent = hhmmss(c.clock)
      if (playBtn.current) playBtn.current.textContent = c.playing ? '❚❚' : '▶'
      const m = Math.floor(c.clock / 60)
      if (m !== lastMinute) {
        lastMinute = m
        setClk(c.clock) // once per minute of simulated time: the freeze menu and its enablement
      }
    })
  }, [])
  const d = displayed(s)
  const frozenAt = s.state?.shift.frozen_at ?? null
  const onRoad = (d?.evaluated.routes ?? []).filter(
    (r) => r.used && r.depart <= clk && clk < r.back && r.disabled_at == null,
  )
  const canFreeze = isEditable(s) && (frozenAt == null || clk >= frozenAt)
  const doFreeze = (v: string | null) => {
    setMenu(false)
    clock.pause()
    void s.freeze(clockStore.getState().clock, v)
  }
  return (
    <div className="relative z-20 flex items-center gap-2 border-b px-2" style={{ height: SCRUB_H, borderColor: 'var(--line)', background: 'var(--bg)' }} data-testid="scrubber">
      <button ref={playBtn} className="btn h-[22px] w-[30px] justify-center px-0 text-[10px]" title={`${tr('play')} / ${tr('pause')} (Space)`} onClick={() => clock.toggle()} data-testid="play">▶</button>
      <select
        className="sel h-[22px] text-[11px]"
        aria-label={tr('speed')}
        value={speed}
        data-testid="speed"
        onChange={(e) => {
          const v = Number(e.target.value)
          setSpeed(v)
          clock.speed(v)
        }}
      >
        {SPEEDS.map((x) => <option key={x} value={x}>{x}×</option>)}
      </select>
      <span ref={readout} className="num w-[64px] text-[12px]" data-testid="clock-readout">{hhmmss(clockStore.getState().clock)}</span>
      <div className="relative">
        <div className="flex">
          <button className="btn h-[22px] rounded-r-none text-[11px]" disabled={!canFreeze} onClick={() => doFreeze(null)} data-testid="freeze">{tr('freeze_here')}</button>
          <button className="btn h-[22px] rounded-l-none border-l-0 px-1.5 text-[10px]" disabled={!canFreeze} onClick={() => setMenu(!menu)} aria-label={tr('freeze_menu')} data-testid="freeze-menu">▾</button>
        </div>
        {menu && (
          <div className="absolute left-0 top-[26px] z-30 min-w-[180px] rounded border py-1 shadow-lg" style={{ background: 'var(--elev)', borderColor: 'var(--line)' }}>
            <div className="px-2 pb-1 text-[10.5px]" style={{ color: 'var(--muted)' }}>{tr('with_breakdown')}</div>
            {onRoad.length === 0 && <div className="px-2 text-[11px]" style={{ color: 'var(--muted)' }}>—</div>}
            {onRoad.map((r) => (
              <button key={r.vehicle_id} className="block w-full px-2 py-1 text-left text-[12px] hover:bg-[#1b2740]" onClick={() => doFreeze(r.vehicle_id)} data-testid={`breakdown-${r.vehicle_id}`}>
                {r.vehicle_id}
              </button>
            ))}
          </div>
        )}
      </div>
      <div className="flex-1" />
      <button className="btn h-[22px] text-[11px]" onClick={() => useScale.getState().reset()} title={`${tr('reset_zoom')} (0)`} data-testid="zoom-reset">{tr('reset_zoom')}</button>
      <span className="hidden">{width}</span>
    </div>
  )
}

function blockColor(a: Activity, color: string): string {
  if (a.kind.type === 'break') return C.brk
  if (a.kind.type === 'reload') return C.panel
  return color
}

export function GanttPane() {
  const tr = useT()
  const s = useStore()
  const scale = useScale()
  const [boxRef, size] = useSize<HTMLDivElement>()
  const svgRef = useRef<SVGSVGElement>(null)
  const playhead = useRef<SVGGElement>(null)
  const pastShade = useRef<SVGRectElement>(null)
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null)
  const [drag, setDrag] = useState<DragState | null>(null)
  const dragRef = useRef<DragState | null>(null)
  dragRef.current = drag
  countRender('gantt')
  const d = displayed(s)
  const hasPlan = !!d && !!s.session
  const p = s.session?.problem
  const plotW = Math.max(100, size.w - LABEL_W)
  const lanesH = Math.max(60, size.h - SCRUB_H - AXIS_H - STRIP_H)
  const vehicles = p?.vehicles ?? []
  const laneH = Math.max(22, Math.min(64, lanesH / Math.max(1, vehicles.length)))
  const { v0, v1 } = scale
  const x = (t: number) => toX(t, v0, v1, plotW)

  // domain from the fleet's shifts
  useEffect(() => {
    if (!p || !p.vehicles.length) return
    const t0 = Math.min(...p.vehicles.map((v) => v.shift.start))
    const t1 = Math.max(...p.vehicles.map((v) => v.shift.end))
    const st = useScale.getState()
    if (st.t0 !== t0 || st.t1 !== t1) st.setDomain(t0, t1)
    clock.setEnd(t1)
  }, [p])

  // playhead follows the clock via the DOM
  useEffect(() => {
    const apply = () => {
      const c = clockStore.getState().clock
      const st = useScale.getState()
      const px = toX(c, st.v0, st.v1, plotW)
      if (playhead.current) playhead.current.setAttribute('transform', `translate(${LABEL_W + px},0)`)
      if (pastShade.current) pastShade.current.setAttribute('width', String(Math.max(0, Math.min(px, plotW))))
    }
    apply()
    const a = clockStore.subscribe(apply)
    const b = useScale.subscribe(apply)
    return () => {
      a()
      b()
    }
  }, [plotW])

  // keyboard: space play, 0 reset, +/- zoom, Esc cancels a drag
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return
      if (e.key === ' ') {
        e.preventDefault()
        clock.toggle()
      } else if (e.key === '0') useScale.getState().reset()
      else if (e.key === '+' || e.key === '=') useScale.getState().zoomAt((useScale.getState().v0 + useScale.getState().v1) / 2, 0.7)
      else if (e.key === '-') useScale.getState().zoomAt((useScale.getState().v0 + useScale.getState().v1) / 2, 1 / 0.7)
      else if (e.key === 'Escape') setDrag(null)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  // wheel zoom around the cursor (non-passive)
  useEffect(() => {
    const el = svgRef.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const r = el.getBoundingClientRect()
      const px = e.clientX - r.left - LABEL_W
      const st = useScale.getState()
      st.zoomAt(toT(px, st.v0, st.v1, plotW), e.deltaY > 0 ? 1.15 : 1 / 1.15)
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [plotW, hasPlan])

  const grid = useMemo(() => {
    const out: number[] = []
    const span = v1 - v0
    const step = span > 6 * 3600 ? 1800 : span > 2 * 3600 ? 900 : 300
    for (let t = Math.ceil(v0 / step) * step; t <= v1; t += step) out.push(t)
    return { ticks: out, step }
  }, [v0, v1])

  if (!d || !p || !s.state) return <div ref={boxRef} className="h-full" />
  const routes = new Map(d.evaluated.routes.map((r) => [r.vehicle_id, r]))
  const items = new Map(d.plan.routes.map((r) => [r.vehicle_id, r.items]))
  const jobs = new Map(p.jobs.map((j) => [j.id, j]))
  const frozenAt = s.state.shift.frozen_at
  const editable = isEditable(s)
  const focusJob = s.hover?.kind === 'stop' ? s.hover.jobId : s.selected?.kind === 'stop' ? s.selected.jobId : null
  const focus = focusJob ? jobs.get(focusJob) : undefined

  // ---- pointer handling for the time axis (click = set clock, drag = pan)
  const onAxisDown = (e: React.PointerEvent) => {
    const startX = e.clientX
    let moved = false
    const startV = useScale.getState().v0
    const span = useScale.getState().v1 - startV
    const el = e.currentTarget as Element
    el.setPointerCapture(e.pointerId)
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - startX
      if (Math.abs(dx) > 3) moved = true
      if (moved) useScale.getState().setView(startV - (dx / plotW) * span, startV - (dx / plotW) * span + span)
    }
    const up = (ev: PointerEvent) => {
      el.removeEventListener('pointermove', move as EventListener)
      el.removeEventListener('pointerup', up as EventListener)
      if (!moved) {
        const r = svgRef.current?.getBoundingClientRect()
        if (r) {
          const st = useScale.getState()
          clock.set(toT(ev.clientX - r.left - LABEL_W, st.v0, st.v1, plotW))
        }
      }
    }
    el.addEventListener('pointermove', move as EventListener)
    el.addEventListener('pointerup', up as EventListener)
  }

  // ---- block dragging (S16)
  const laneTop = (i: number) => SCRUB_H + AXIS_H + i * laneH
  const stripTop = SCRUB_H + AXIS_H + vehicles.length * laneH
  const targetAt = (clientX: number, clientY: number, from: Source, item: RouteItem): DragState['target'] & object | null => {
    const r = svgRef.current?.getBoundingClientRect()
    if (!r) return null
    const px = clientX - r.left - LABEL_W
    const py = clientY - r.top
    const st = useScale.getState()
    const tm = toT(px, st.v0, st.v1, plotW)
    if (py >= stripTop && py < stripTop + STRIP_H) return item.type === 'stop' ? { kind: 'pool' } : null
    const lane = Math.floor((py - SCRUB_H - AXIS_H) / laneH)
    const v = vehicles[lane]
    if (!v) return null
    if (item.type !== 'stop' && v.id !== from.vehicleId) return null
    const route = routes.get(v.id)
    const starts = (route?.activities ?? []).map((a) => a.start)
    const plen = s.state?.shift.locked[v.id]?.length ?? 0
    return { kind: 'before', vehicleId: v.id, index: indexAtTime(starts, tm, plen) }
  }

  const startBlockDrag = (e: React.PointerEvent, from: Source, item: RouteItem, dur: number) => {
    if (!editable || e.button !== 0) return
    e.stopPropagation()
    const sx = e.clientX
    const sy = e.clientY
    let st: DragState = { from, item, dur, x: sx, y: sy, started: false, target: null, markerT: null, laneIdx: null }
    const move = (ev: PointerEvent) => {
      if (!st.started && Math.hypot(ev.clientX - sx, ev.clientY - sy) <= 4) return
      const target = targetAt(ev.clientX, ev.clientY, from, item)
      let markerT: number | null = null
      let laneIdx: number | null = null
      if (target?.kind === 'before') {
        laneIdx = vehicles.findIndex((v) => v.id === target.vehicleId)
        const r = routes.get(target.vehicleId)
        const acts = r?.activities ?? []
        const prev = acts[target.index - 1]
        markerT = prev ? prev.end : (r?.depart ?? null)
      }
      st = { ...st, started: true, x: ev.clientX, y: ev.clientY, target, markerT, laneIdx }
      setDrag(st)
    }
    const up = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      const cur = dragRef.current
      setDrag(null)
      if (!cur || !cur.started || !cur.target) {
        if (!st.started && item.type === 'stop') s.setSelected({ kind: 'stop', jobId: item.job_id })
        return
      }
      const target = cur.target
      if (isNoop(from, target)) return
      const state = useStore.getState().state
      if (!state) return
      const pre = precheck(item, from, target, state.shift)
      if (pre) {
        useStore.getState().toast(pre.rule === 'K1' ? t('K1', { time: state.shift.frozen_at != null ? hhmm(state.shift.frozen_at) : '' }) : t('pinned_unpin_first', { v: pre.vehicle ?? '' }), 'bad')
        return
      }
      const op = moveOp(from, target, (v) => items.get(v)?.length ?? 0)
      void useStore.getState().edit(op)
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
  }

  const blocks = vehicles.map((v, li) => {
    const r: EvaluatedRoute | undefined = routes.get(v.id)
    const color = vehicleColor(v.color_index)
    const y = laneTop(li)
    const mid = y + laneH / 2
    const bh = Math.min(laneH - 6, 22)
    const plen = s.state?.shift.locked[v.id]?.length ?? 0
    const disabledAt = s.state?.shift.disabled[v.id]
    const solo = s.ui.solo
    const laneOpacity = solo && solo !== v.id ? 0.25 : 1
    const its = items.get(v.id) ?? []
    return (
      <g key={v.id} data-testid={`lane-${v.id}`} opacity={laneOpacity}>
        <rect x={LABEL_W} y={y} width={plotW} height={laneH} fill={li % 2 ? '#080d17' : 'transparent'} />
        {/* off-shift shading */}
        <rect x={LABEL_W} y={y} width={Math.max(0, x(v.shift.start))} height={laneH} fill="url(#offshift)" />
        <rect x={LABEL_W + x(v.shift.end)} y={y} width={Math.max(0, plotW - x(v.shift.end))} height={laneH} fill="url(#offshift)" />
        {disabledAt != null && <rect x={LABEL_W + x(disabledAt)} y={y} width={Math.max(0, plotW - x(disabledAt))} height={laneH} fill="url(#disabled)" />}
        <text x={8} y={mid + 4} fill={C.text} fontSize={11.5} fontWeight={600}>{v.id}</text>
        <rect x={0} y={y + 4} width={3} height={laneH - 8} fill={color} />
        {r?.legs.map((l, i) => (
          <rect key={`l${i}`} x={LABEL_W + x(l.depart)} y={mid - 1.5} width={Math.max(1, x(l.arrive) - x(l.depart))} height={3} fill={color} opacity={0.6} />
        ))}
        {r?.activities.map((a) => {
          const i = a.item_index
          const it = its[i]
          const job = a.kind.type === 'stop' ? jobs.get(a.kind.job_id) : undefined
          const waitX = LABEL_W + x(a.start - a.wait)
          const isFocus = job && focusJob === job.id
          const bad = a.violations.length > 0
          const w = Math.max(2, x(a.end) - x(a.start))
          const locked = i < plen
          const pinned = job && s.state?.shift.pinned[job.id]
          const block = (
            <g
              key={`a${i}`}
              data-testid={a.kind.type === 'stop' ? 'gantt-block' : `gantt-${a.kind.type}`}
              data-job={job?.id ?? ''}
              style={{ cursor: locked || !editable ? 'default' : 'grab' }}
              onPointerDown={(e) => it && !locked && startBlockDrag(e, { vehicleId: v.id, index: i }, it, a.end - a.start)}
              onMouseEnter={(e) => {
                if (job) s.setHover({ kind: 'stop', jobId: job.id })
                const text = job
                  ? `${job.customer_name} · ${hhmm(a.arrival)}${a.wait > 0 ? ` +${Math.round(a.wait / 60)}′` : ''} → ${hhmm(a.start)}–${hhmm(a.end)}${bad ? ' · ' + a.violations.map(violationText).join(', ') : ''}`
                  : a.kind.type === 'break' ? `${tr('break')} ${hhmm(a.start)}–${hhmm(a.end)}` : `${tr('reload')} ${hhmm(a.start)}–${hhmm(a.end)}`
                setTip({ x: e.nativeEvent.offsetX, y: e.nativeEvent.offsetY, text })
              }}
              onMouseLeave={() => {
                s.setHover(null)
                setTip(null)
              }}
            >
              {a.wait > 0 && <rect x={waitX} y={mid - 5} width={Math.max(0, LABEL_W + x(a.start) - waitX)} height={10} fill="url(#hatch)" />}
              <rect
                x={LABEL_W + x(a.start)}
                y={mid - bh / 2}
                width={w}
                height={bh}
                rx={3}
                fill={blockColor(a, color)}
                fillOpacity={a.kind.type === 'stop' ? (locked ? 0.55 : 0.92) : 0.9}
                stroke={bad ? C.bad : a.kind.type === 'reload' ? C.reload : isFocus ? '#fff' : 'none'}
                strokeWidth={bad ? 1.5 : 1.2}
              />
              {a.kind.type === 'stop' && w > 12 && (
                <text x={LABEL_W + x(a.start) + w / 2} y={mid + 3.5} textAnchor="middle" fontSize={10} fontWeight={600} fill={C.bg} style={{ pointerEvents: 'none' }}>
                  {a.kind.seq}
                </text>
              )}
              {pinned && <text x={LABEL_W + x(a.start) + 2} y={mid - bh / 2 + 8} fontSize={8} fill={C.pin} data-testid="gantt-pin">📌</text>}
              {a.kind.type === 'reload' && <line x1={LABEL_W + x(a.end)} x2={LABEL_W + x(a.end)} y1={y + 2} y2={y + laneH - 2} stroke={C.reload} strokeDasharray="2 2" />}
              {bad && w > 0 && laneH >= 30 && (
                <text x={LABEL_W + x(a.end) + 3} y={mid - bh / 2 + 7} fontSize={9} fill="#fca5a5">!</text>
              )}
            </g>
          )
          return block
        })}
        {focus && r?.activities.some((a) => a.kind.type === 'stop' && a.kind.job_id === focus.id) && (
          <g data-testid="window-bracket">
            <path
              d={`M${LABEL_W + x(focus.time_window.start)},${y + 3} v-2 H${LABEL_W + x(focus.time_window.end)} v2`}
              stroke={C.warn}
              fill="none"
              strokeWidth={1.2}
            />
          </g>
        )}
      </g>
    )
  })

  const unassignedChips = d.plan.unassigned.map((id, i) => {
    const j = jobs.get(id)
    if (!j) return null
    const cx = LABEL_W + x(j.time_window.start)
    return (
      <g
        key={id}
        data-testid="gantt-chip"
        style={{ cursor: editable ? 'grab' : 'default' }}
        onPointerDown={(e) => startBlockDrag(e, { vehicleId: null, index: i }, { type: 'stop', job_id: id }, j.service_duration)}
      >
        <rect x={cx} y={stripTop + 4} width={Math.max(28, x(j.time_window.start + j.service_duration) - x(j.time_window.start))} height={STRIP_H - 8} rx={3} fill="#334155" stroke={j.kind === 'rush' ? C.rush : 'none'} />
        <text x={cx + 3} y={stripTop + STRIP_H / 2 + 3.5} fontSize={9.5} fill={C.text}>{id}</text>
      </g>
    )
  })

  const totalH = SCRUB_H + AXIS_H + vehicles.length * laneH + STRIP_H
  return (
    <div ref={boxRef} className="relative h-full overflow-hidden" data-testid="gantt">
      <Scrubber width={plotW} />
      <svg ref={svgRef} width={size.w} height={Math.max(totalH, size.h)} className="absolute left-0 top-0" style={{ touchAction: 'none' }}>
        <defs>
          <pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="5" height="5" fill="transparent" />
            <line x1="0" y1="0" x2="0" y2="5" stroke={C.wait} strokeWidth="2" />
          </pattern>
          <pattern id="offshift" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="6" height="6" fill="rgba(19,28,46,0.55)" />
          </pattern>
          <pattern id="disabled" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="7" height="7" fill="rgba(127,29,29,0.12)" />
            <line x1="0" y1="0" x2="0" y2="7" stroke={C.disabledStripe} strokeWidth="2.5" />
          </pattern>
        </defs>
        {/* axis */}
        <g transform={`translate(0,${SCRUB_H})`}>
          <rect x={LABEL_W} y={0} width={plotW} height={AXIS_H} fill={C.panel} onPointerDown={onAxisDown} onDoubleClick={() => useScale.getState().reset()} style={{ cursor: 'ew-resize' }} data-testid="gantt-axis" />
          {grid.ticks.map((tk) => (
            <text key={tk} x={LABEL_W + x(tk) + 3} y={13} fontSize={10} fill={C.muted} className="num" style={{ pointerEvents: 'none' }}>
              {tk % 1800 === 0 || grid.step < 1800 ? hhmm(tk) : ''}
            </text>
          ))}
        </g>
        {grid.ticks.map((tk) => (
          <line key={`g${tk}`} data-testid="gridline" x1={LABEL_W + x(tk)} x2={LABEL_W + x(tk)} y1={SCRUB_H + AXIS_H} y2={stripTop} stroke={C.line} strokeWidth={tk % 3600 === 0 ? 1 : 0.5} />
        ))}
        {blocks}
        {/* unassigned strip */}
        <rect x={LABEL_W} y={stripTop} width={plotW} height={STRIP_H} fill="#0a0f1a" stroke={drag?.target?.kind === 'pool' ? C.focus2 : C.line} data-testid="gantt-strip" />
        <text x={8} y={stripTop + STRIP_H / 2 + 3.5} fontSize={10} fill={C.muted}>{tr('unassigned')}</text>
        {unassignedChips}
        {/* past shading (visual only) */}
        <rect ref={pastShade} x={LABEL_W} y={SCRUB_H + AXIS_H} width={0} height={vehicles.length * laneH} fill="rgba(6,9,17,0.38)" style={{ pointerEvents: 'none' }} />
        {/* frozen overlay */}
        {frozenAt != null && (
          <g data-testid="frozen-overlay" style={{ pointerEvents: 'none' }}>
            <rect x={LABEL_W} y={SCRUB_H + AXIS_H} width={Math.max(0, Math.min(plotW, x(frozenAt)))} height={vehicles.length * laneH} fill={C.frozen} />
            <line x1={LABEL_W + x(frozenAt)} x2={LABEL_W + x(frozenAt)} y1={SCRUB_H + AXIS_H} y2={stripTop} stroke={C.frozenLine} strokeWidth={1.5} />
            <text x={LABEL_W + x(frozenAt) + 4} y={SCRUB_H + AXIS_H + 11} fontSize={9.5} fill={C.frozenLine} fontWeight={600}>{tr('frozen', { time: hhmm(frozenAt) })}</text>
          </g>
        )}
        {/* drag marker */}
        {drag?.started && drag.markerT != null && drag.laneIdx != null && (
          <line x1={LABEL_W + x(drag.markerT)} x2={LABEL_W + x(drag.markerT)} y1={laneTop(drag.laneIdx) + 1} y2={laneTop(drag.laneIdx) + laneH - 1} stroke={C.focus2} strokeWidth={2.5} data-testid="drag-marker" />
        )}
        {/* playhead */}
        <g ref={playhead} style={{ pointerEvents: 'none' }} data-testid="playhead">
          <line x1={0} x2={0} y1={SCRUB_H} y2={stripTop + STRIP_H} stroke="#f8fafc" strokeWidth={1.2} />
          <path d={`M-5,${SCRUB_H} h10 l-5,6 z`} fill="#f8fafc" />
        </g>
      </svg>
      {drag?.started && (
        <div
          className="pointer-events-none fixed z-50 h-[18px] rounded border text-[10px]"
          data-testid="drag-ghost"
          style={{
            left: drag.x - 10,
            top: drag.y - 9,
            width: Math.max(20, (drag.dur / (v1 - v0)) * plotW),
            background: drag.target ? 'rgba(56,189,248,0.35)' : 'rgba(239,68,68,0.35)',
            borderColor: drag.target && drag.target.kind === 'before' && s.state.shift.disabled[drag.target.vehicleId] != null ? C.bad : C.focus2,
          }}
        />
      )}
      {tip && !drag && (
        <div className="pointer-events-none absolute z-20 rounded border px-2 py-1 text-[11px]" style={{ left: tip.x + 12, top: tip.y + 12, background: C.elev, borderColor: C.line, maxWidth: 360 }}>
          {tip.text}
        </div>
      )}
    </div>
  )
}
