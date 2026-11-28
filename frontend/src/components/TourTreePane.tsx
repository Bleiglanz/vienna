// Tour tree: one card per vehicle, drag-and-drop between tours, new trips and the pool (S7.2–3).
import { memo, useEffect, useRef, useState } from 'react'
import {
  DndContext, DragOverlay, PointerSensor, pointerWithin, rectIntersection, useDraggable, useDroppable, useSensor, useSensors,
  type CollisionDetection, type DragEndEvent, type DragStartEvent,
} from '@dnd-kit/core'
import { displayed, isEditable, useStore } from '../store/store'
import { clockStore } from '../store/clock'
import { eur, num, t, useT } from '../i18n'
import { hhmm, hmm, mins } from '../lib/time'
import { vehicleColor } from '../lib/colors'
import { postalCode, skillLabel, violationText } from '../lib/model'
import { isNoop, moveOp, precheck, type Source, type Target } from '../lib/moves'
import type { Activity, EvaluatedRoute, Job, RouteItem, Vehicle } from '../types/generated'

type DragData = { from: Source; item: RouteItem; label: string }

const enc = (v: string | null, i: number) => `drag|${v ?? ''}|${i}`

function LockIcon() {
  return (
    <svg width="10" height="11" viewBox="0 0 10 11" aria-label={t('locked_row')} data-testid="lock-icon">
      <rect x="1" y="5" width="8" height="6" rx="1" fill="#475569" />
      <path d="M3 5V3.5a2 2 0 0 1 4 0V5" stroke="#475569" strokeWidth="1.4" fill="none" />
    </svg>
  )
}

function PinIcon({ solid }: { solid: boolean }) {
  return (
    <svg width="11" height="11" viewBox="0 0 12 12">
      <path d="M4 1h4l-.6 3.2L9.5 6.5H6.6V11L6 11.6 5.4 11V6.5H2.5l2.1-2.3z" fill={solid ? '#E2E8F0' : 'none'} stroke="#E2E8F0" strokeWidth="0.9" />
    </svg>
  )
}

/** Check mark for served stops; follows the clock without re-rendering React. */
function ServedMark({ end }: { end: number }) {
  const ref = useRef<HTMLSpanElement>(null)
  useEffect(() => {
    const apply = () => {
      if (ref.current) ref.current.style.visibility = clockStore.getState().clock >= end ? 'visible' : 'hidden'
    }
    apply()
    return clockStore.subscribe(apply)
  }, [end])
  return <span ref={ref} className="text-[11px]" style={{ color: '#10B981', visibility: 'hidden' }} data-testid="served">✓</span>
}

function DropLine({ id, disabled }: { id: string; disabled?: boolean }) {
  const { setNodeRef, isOver } = useDroppable({ id, disabled })
  return <div ref={setNodeRef} className="relative h-[3px]" style={{ background: isOver ? 'var(--focus)' : 'transparent' }} />
}

interface RowProps {
  vehicleId: string | null
  index: number
  item: RouteItem
  activity?: Activity
  job?: Job
  locked: boolean
  draggable: boolean
  color: string
}

const Row = memo(function Row({ vehicleId, index, item, activity, job, locked, draggable, color }: RowProps) {
  const tr = useT()
  const s = useStore()
  const label = item.type === 'stop' ? `${job?.customer_name ?? item.job_id}` : item.type === 'break' ? tr('break') : tr('reload')
  const data: DragData = { from: { vehicleId, index }, item, label }
  const drag = useDraggable({ id: enc(vehicleId, index), data, disabled: !draggable || locked })
  const drop = useDroppable({ id: `before|${vehicleId ?? ''}|${index}`, disabled: vehicleId === null || locked })
  const selected = item.type === 'stop' && s.selected?.kind === 'stop' && s.selected.jobId === item.job_id
  const hovered = item.type === 'stop' && s.hover?.kind === 'stop' && s.hover.jobId === item.job_id
  const pendingKey = enc(vehicleId, index)
  const pinnedTo = item.type === 'stop' ? s.state?.shift.pinned[item.job_id] : undefined
  const onboard = item.type === 'stop' && vehicleId && s.state?.shift.onboard[item.job_id] === vehicleId
  const style: React.CSSProperties = {
    opacity: s.pending === pendingKey || drag.isDragging ? 0.6 : locked ? 0.7 : 1,
    background: selected ? '#16243a' : hovered ? 'var(--elev)' : undefined,
    borderTop: drop.isOver ? '2px solid var(--focus)' : '2px solid transparent',
  }
  const setRefs = (el: HTMLDivElement | null) => {
    drag.setNodeRef(el)
    drop.setNodeRef(el)
  }
  if (item.type === 'reload' && activity) {
    return (
      <div ref={setRefs} {...drag.attributes} {...drag.listeners} style={style} data-testid="reload-row" className="flex items-center gap-2 px-2 py-[3px]">
        <div className="h-px flex-1" style={{ background: 'var(--reload)' }} />
        <span className="text-[11px]" style={{ color: 'var(--reload)' }}>
          {tr('reload_row', { d: mins(activity.end - activity.start), time: hhmm(activity.start) })}
        </span>
        <div className="h-px flex-1" style={{ background: 'var(--reload)' }} />
        {locked ? <LockIcon /> : vehicleId && (
          <button className="text-[10.5px]" style={{ color: 'var(--muted)' }} onClick={() => void s.edit({ op: 'remove_item', vehicle_id: vehicleId, index })} title={tr('remove')} data-testid="remove-reload">✕</button>
        )}
      </div>
    )
  }
  if (item.type === 'break' && activity) {
    return (
      <div ref={setRefs} {...drag.attributes} {...drag.listeners} style={style} data-testid="break-row" className="flex items-center gap-2 px-2 py-[3px]" onClick={() => vehicleId && s.setSelected({ kind: 'item', vehicleId, index })}>
        <span className="h-3 w-3 rounded-sm" style={{ background: 'var(--break)' }} />
        <span className="text-[11.5px]" style={{ color: '#93c5fd' }}>{tr('break_row', { d: mins(activity.end - activity.start), time: hhmm(activity.start) })}</span>
        <div className="flex-1" />
        {locked ? <LockIcon /> : vehicleId && (
          <button className="text-[10.5px]" style={{ color: 'var(--muted)' }} onClick={(e) => { e.stopPropagation(); void s.edit({ op: 'remove_item', vehicle_id: vehicleId, index }) }} title={tr('remove')} data-testid="remove-break">✕</button>
        )}
      </div>
    )
  }
  if (item.type !== 'stop' || !job) return null
  const del = job.delivery
  const emp = job.pickup_empties
  return (
    <div
      ref={setRefs}
      {...drag.attributes}
      {...drag.listeners}
      style={style}
      className="group flex cursor-grab items-center gap-1.5 px-2 py-[3px]"
      data-testid="stop-row"
      data-job={job.id}
      data-vehicle={vehicleId ?? ''}
      onMouseEnter={() => s.setHover({ kind: 'stop', jobId: job.id })}
      onMouseLeave={() => s.setHover(null)}
      onClick={() => s.setSelected({ kind: 'stop', jobId: job.id })}
    >
      <span className="num w-[18px] shrink-0 text-center text-[10.5px] font-semibold rounded-full" style={{ background: activity ? color : '#334155', color: '#060911', lineHeight: '15px' }}>
        {activity?.kind.type === 'stop' ? activity.kind.seq : '·'}
      </span>
      {locked && <LockIcon />}
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1 overflow-hidden whitespace-nowrap">
          <span className="truncate text-[12px]">{job.customer_name}</span>
          {job.kind === 'rush' && <span className="pill pill-rush" data-testid="rush-tag">{tr('rush_tag')}</span>}
          {onboard && <span className="pill pill-mute" data-testid="onboard-tag">{tr('on_board')}</span>}
          {activity && <ServedMark end={activity.end} />}
          {activity?.violations.map((v, i) => <span key={i} className="pill pill-bad" data-testid="violation-pill">{violationText(v)}</span>)}
        </div>
        <div className="flex items-center gap-1 overflow-hidden whitespace-nowrap text-[10.5px]" style={{ color: 'var(--muted)' }}>
          <span className="num">{postalCode(job.district)}</span>
          <span className="num">{hhmm(job.time_window.start)}–{hhmm(job.time_window.end)}</span>
          {activity && <span className="num" style={{ color: 'var(--text-2)' }}>▸{hhmm(activity.start)}</span>}
          {del.crates > 0 && <span className="num">−{del.crates} {tr('unit_crates')}</span>}
          {del.pallets > 0 && <span className="num">−{del.pallets} {tr('unit_pallets')}</span>}
          {emp.crates > 0 && <span className="num" style={{ color: '#7dd3fc' }}>+{emp.crates} {tr('unit_crates')}</span>}
          {emp.pallets > 0 && <span className="num" style={{ color: '#7dd3fc' }}>+{emp.pallets} {tr('unit_pallets')}</span>}
        </div>
      </div>
      {vehicleId && !locked && (
        <button
          className={`shrink-0 ${pinnedTo ? '' : 'opacity-0 group-hover:opacity-100'}`}
          title={pinnedTo ? tr('pinned') : tr('pinned')}
          data-testid="pin-toggle"
          aria-pressed={!!pinnedTo}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation()
            void s.edit(pinnedTo ? { op: 'unpin', job_id: job.id } : { op: 'pin', job_id: job.id })
          }}
        >
          <PinIcon solid={!!pinnedTo} />
        </button>
      )}
    </div>
  )
})

function Bar({ label, frac, text }: { label: string; frac: number; text: string }) {
  const over = frac > 1
  return (
    <div className="flex items-center gap-1" title={label}>
      <span className="w-[42px] text-[10px]" style={{ color: 'var(--muted)' }}>{label}</span>
      <div className="h-[4px] w-[54px] rounded" style={{ background: 'var(--line)' }}>
        <div className="h-full rounded" style={{ width: `${Math.min(frac, 1) * 100}%`, background: over ? '#EF4444' : frac > 0.9 ? '#F59E0B' : '#10B981' }} />
      </div>
      <span className="num w-[34px] text-[10px]" style={{ color: over ? '#fca5a5' : 'var(--text-2)' }}>{text}</span>
    </div>
  )
}

function NewTripZone({ vehicleId, disabled }: { vehicleId: string; disabled: boolean }) {
  const tr = useT()
  const { setNodeRef, isOver } = useDroppable({ id: `trip|${vehicleId}`, disabled })
  return (
    <div ref={setNodeRef} data-testid={`new-trip-${vehicleId}`} className="flex h-[22px] flex-1 items-center justify-center rounded border border-dashed text-[10.5px]" style={{ borderColor: isOver ? 'var(--reload)' : 'var(--line)', color: isOver ? 'var(--reload)' : 'var(--muted)' }}>
      {tr('new_trip')}
    </div>
  )
}

function VehicleCard({ v, route, items }: { v: Vehicle; route: EvaluatedRoute; items: RouteItem[] }) {
  const tr = useT()
  const s = useStore()
  const color = vehicleColor(v.color_index)
  const editable = isEditable(s)
  const collapsed = s.ui.collapsed[v.id] ?? false
  const ticked = s.ui.ticked.includes(v.id)
  const plen = s.state?.shift.locked[v.id]?.length ?? 0
  const disabledAt = s.state?.shift.disabled[v.id]
  const jobs = new Map(s.session?.problem.jobs.map((j) => [j.id, j]))
  const limit = s.session?.problem.rules.max_continuous_driving ?? 16200
  const drive = route.max_drive_since_break_s
  const selected = s.selected?.kind === 'vehicle' && s.selected.vehicleId === v.id
  const endDrop = useDroppable({ id: `end|${v.id}`, disabled: !editable || disabledAt != null })
  const solo = s.ui.solo === v.id
  return (
    <section
      className="mb-1.5 rounded border"
      data-testid={`card-${v.id}`}
      style={{ borderColor: selected ? '#2b4a6b' : 'var(--line)', background: 'var(--panel)', opacity: route.used || disabledAt != null ? 1 : 0.55 }}
    >
      <header className="flex cursor-pointer items-center gap-1.5 px-2 pt-1.5" onClick={() => s.setSelected({ kind: 'vehicle', vehicleId: v.id })}>
        <input
          type="checkbox"
          checked={ticked}
          title={tr('select_for_regional')}
          data-testid={`tick-${v.id}`}
          onClick={(e) => e.stopPropagation()}
          onChange={() => s.setUi({ ticked: ticked ? s.ui.ticked.filter((x) => x !== v.id) : [...s.ui.ticked, v.id] })}
        />
        <span className="h-4 w-[3px] rounded" style={{ background: color }} />
        <span className="text-[12.5px] font-semibold">{v.label}</span>
        <span className="text-[10.5px]" style={{ color: 'var(--muted)' }}>{v.profile === 'truck' ? tr('truck') : tr('van')} · {v.depot_id}</span>
        {disabledAt != null && <span className="pill pill-bad" data-testid={`out-of-service-${v.id}`}>{tr('out_of_service', { time: hhmm(disabledAt) })}</span>}
        <div className="flex-1" />
        <button
          className="chip"
          aria-pressed={solo}
          data-testid={`solo-${v.id}`}
          style={solo ? { color: '#bae6fd', borderColor: '#1f6f93' } : undefined}
          onClick={(e) => { e.stopPropagation(); s.setUi({ solo: solo ? null : v.id }) }}
        >
          {tr('solo')}
        </button>
        <button className="w-4 text-[10px]" style={{ color: 'var(--muted)' }} data-testid={`collapse-${v.id}`} title={collapsed ? tr('expand') : tr('collapse')} onClick={(e) => { e.stopPropagation(); s.setUi({ collapsed: { ...s.ui.collapsed, [v.id]: !collapsed } }) }}>
          {collapsed ? '▸' : '▾'}
        </button>
      </header>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 px-2 pb-1 pt-0.5">
        <div className="flex gap-1">{v.skills.map((k) => <span key={k} className="chip">{skillLabel(k)}</span>)}</div>
        <Bar label={tr('peak_weight')} frac={route.peak_load.weight_kg / v.capacity.weight_kg} text={`${num((route.peak_load.weight_kg / v.capacity.weight_kg) * 100)}%`} />
        <Bar label={tr('peak_crates')} frac={route.peak_load.crates / v.capacity.crates} text={`${num((route.peak_load.crates / v.capacity.crates) * 100)}%`} />
        <span className="num text-[10px]" style={{ color: route.peak_load.pallets > v.capacity.pallets ? '#fca5a5' : 'var(--text-2)' }}>{tr('pallets_short')} {route.peak_load.pallets}/{v.capacity.pallets}</span>
        <span className="num text-[10px]" data-testid={`drive-${v.id}`} title={tr('driving_time')} style={{ color: drive > limit ? '#fca5a5' : drive > 0.9 * limit ? '#F59E0B' : 'var(--text-2)' }}>
          ⏱ {hmm(drive)} / {hmm(limit)}
        </span>
        {route.used && (
          <span className="num text-[10px]" style={{ color: 'var(--text-2)' }}>
            {hhmm(route.depart)}–{hhmm(route.back)} · <span data-testid={`trips-${v.id}`}>{route.trips}</span>× · {eur(route.cost)}
          </span>
        )}
        {route.violations.map((x, i) => <span key={i} className="pill pill-bad" data-testid="violation-pill">{violationText(x)}</span>)}
      </div>
      {!collapsed && (
        <div className="pb-1">
          {items.map((it, i) => (
            <Row
              key={`${it.type}:${it.type === 'stop' ? it.job_id : i}`}
              vehicleId={v.id}
              index={i}
              item={it}
              activity={route.activities[i]}
              job={it.type === 'stop' ? jobs.get(it.job_id) : undefined}
              locked={i < plen}
              draggable={editable && disabledAt == null}
              color={color}
            />
          ))}
          <div ref={endDrop.setNodeRef} className="mx-2 h-[6px] rounded" style={{ background: endDrop.isOver ? 'var(--focus)' : 'transparent' }} data-testid={`end-${v.id}`} />
          {disabledAt == null && (
            <div className="flex gap-1.5 px-2 pt-0.5">
              <NewTripZone vehicleId={v.id} disabled={!editable} />
              <button className="btn h-[22px] text-[10.5px]" disabled={!editable || !route.used} onClick={() => void s.edit({ op: 'auto_breaks', vehicle_id: v.id })} data-testid={`auto-breaks-${v.id}`}>
                {tr('auto_breaks')}
              </button>
            </div>
          )}
        </div>
      )}
    </section>
  )
}

function Pool() {
  const tr = useT()
  const s = useStore()
  const d = displayed(s)
  const { setNodeRef, isOver } = useDroppable({ id: 'pool', disabled: !isEditable(s) })
  const jobs = new Map(s.session?.problem.jobs.map((j) => [j.id, j]))
  const list = d?.plan.unassigned ?? []
  return (
    <section ref={setNodeRef} className="mb-2 rounded border" data-testid="pool" style={{ borderColor: isOver ? 'var(--focus)' : list.length ? '#7f1d1d' : 'var(--line)', background: 'var(--panel)' }}>
      <header className="flex cursor-pointer items-center gap-2 px-2 py-1.5" onClick={() => s.setUi({ unassignedOpen: !s.ui.unassignedOpen })}>
        <span className="text-[12.5px] font-semibold">{tr('unassigned')}</span>
        <span className="num pill pill-mute" data-testid="pool-count">{list.length}</span>
        <div className="flex-1" />
        <span className="text-[10px]" style={{ color: 'var(--muted)' }}>{s.ui.unassignedOpen ? '▾' : '▸'}</span>
      </header>
      {s.ui.unassignedOpen && (
        <div className="pb-1">
          {list.length === 0 && <div className="px-2 pb-1 text-[11px]" style={{ color: 'var(--muted)' }}>{tr('none_unassigned')}</div>}
          {list.map((id, i) => (
            <Row key={id} vehicleId={null} index={i} item={{ type: 'stop', job_id: id }} job={jobs.get(id)} locked={false} draggable={isEditable(s)} color="#64748B" />
          ))}
        </div>
      )}
    </section>
  )
}

/** Pointer-based hit testing; falls back to rectangle overlap between rows. */
const collision: CollisionDetection = (args) => {
  const hits = pointerWithin(args)
  return hits.length ? hits : rectIntersection(args)
}

function decodeTarget(id: string): Target | null {
  const [kind, a, b] = id.split('|')
  if (kind === 'pool') return { kind: 'pool' }
  if (kind === 'trip' && a) return { kind: 'new_trip', vehicleId: a }
  if (kind === 'end' && a) return { kind: 'end', vehicleId: a }
  if (kind === 'before' && a) return { kind: 'before', vehicleId: a, index: Number(b) }
  return null
}

export function TourTreePane() {
  const s = useStore()
  const d = displayed(s)
  const [drag, setDrag] = useState<DragData | null>(null)
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }))
  if (!d || !s.session) return <div className="h-full" />
  const routes = new Map(d.evaluated.routes.map((r) => [r.vehicle_id, r]))
  const items = new Map(d.plan.routes.map((r) => [r.vehicle_id, r.items]))

  const onStart = (e: DragStartEvent) => setDrag((e.active.data.current as DragData | undefined) ?? null)
  const onEnd = (e: DragEndEvent) => {
    setDrag(null)
    const data = e.active.data.current as DragData | undefined
    const overId = e.over?.id
    if (!data || overId == null) return
    const target = decodeTarget(String(overId))
    if (!target || isNoop(data.from, target)) return
    const st = useStore.getState()
    if (!st.state) return
    if (data.item.type !== 'stop' && (target.kind === 'pool' || target.kind === 'new_trip' || target.vehicleId !== data.from.vehicleId)) {
      st.toast(t('edit_refused'), 'bad')
      return
    }
    const pre = precheck(data.item, data.from, target, st.state.shift)
    if (pre) {
      const frozen = st.state.shift.frozen_at
      st.toast(
        pre.rule === 'K1' ? t('K1', { time: frozen != null ? hhmm(frozen) : '' }) : t('pinned_unpin_first', { v: pre.vehicle ?? '' }),
        'bad',
      )
      return
    }
    const op = moveOp(data.from, target, (v) => items.get(v)?.length ?? 0)
    void st.edit(op, enc(data.from.vehicleId, data.from.index))
  }

  return (
    <DndContext sensors={sensors} collisionDetection={collision} autoScroll={{ threshold: { x: 0, y: 0.08 }, acceleration: 6 }} onDragStart={onStart} onDragEnd={onEnd} onDragCancel={() => setDrag(null)}>
      <div className="scroll-y h-full px-2 pt-2" style={{ opacity: s.preview ? 0.7 : 1 }} data-testid="tour-tree">
        {s.session.problem.vehicles.map((v) => {
          const r = routes.get(v.id)
          return r ? <VehicleCard key={v.id} v={v} route={r} items={items.get(v.id) ?? []} /> : null
        })}
        <Pool />
        <DropLine id="spacer" disabled />
      </div>
      <DragOverlay dropAnimation={null}>
        {drag && (
          <div className="rounded border px-2 py-1 text-[12px] shadow-lg" style={{ background: 'var(--elev)', borderColor: 'var(--focus)' }}>
            {drag.label}
          </div>
        )}
      </DragOverlay>
    </DndContext>
  )
}
