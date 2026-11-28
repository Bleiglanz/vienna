// Application store (zustand). The playback clock lives in ./clock.ts, outside React.
import { create } from 'zustand'
import { api, ApiError } from '../api/client'
import type {
  About,
  CompletedEvent, ConstraintError, EditOp, EvaluatedPlan, IncumbentEvent, Kpis, LegKey, Plan, PlanState,
  ProgressTick, QueuedEvent, RunInfo, SessionView, SolveMode, StartedEvent,
} from '../types/generated'
import { isKey, pct, t, type Key } from '../i18n'
import { hhmm } from '../lib/time'

export type Sel =
  | { kind: 'stop'; jobId: string }
  | { kind: 'vehicle'; vehicleId: string }
  | { kind: 'item'; vehicleId: string; index: number }
  | null

export interface RunUi {
  info: RunInfo
  queued: number | null
  started: StartedEvent | null
  ticks: ProgressTick[]
  t0: number
  previews: number
}

export interface Toast {
  id: number
  text: string
  tone: 'ok' | 'warn' | 'bad' | 'info'
}

export interface UiState {
  engine: string | null
  timeLimitMs: number
  ticked: string[]
  districts: boolean
  threeD: boolean
  names: boolean
  solo: string | null
  rushMode: boolean
  collapsed: Record<string, boolean>
  unassignedOpen: boolean
  aboutOpen: boolean
}

export interface Store {
  session: SessionView | null
  state: PlanState | null
  preview: IncumbentEvent | null
  hover: Sel
  selected: Sel
  run: RunUi | null
  geomVersion: number
  pending: string | null
  toasts: Toast[]
  ui: UiState
  loading: boolean
  /** Author / contact / imprint from the server (`GET /health`). */
  about: About | null
  /** Number of runs that ended (completed or failed); e2e waits on it. */
  runsDone: number
  boot: () => Promise<void>
  loadScenario: (scenarioId: string) => Promise<void>
  edit: (op: EditOp, pendingKey?: string) => Promise<boolean>
  history: (what: 'undo' | 'redo' | 'reset') => Promise<void>
  optimize: (kind: 'global' | 'regional' | 'resequence') => Promise<void>
  cancelRun: () => Promise<void>
  freeze: (at: number, breakdown: string | null) => Promise<boolean>
  inject: (preset: string, lat: number, lon: number, at: number) => Promise<boolean>
  setHover: (s: Sel) => void
  setSelected: (s: Sel) => void
  setUi: (p: Partial<UiState>) => void
  toast: (text: string, tone?: Toast['tone']) => void
  dropToast: (id: number) => void
}

// ---------------------------------------------------------------- geometry cache

const geometry = new Map<string, [number, number][]>()
const inflight = new Set<string>()
export const legKey = (profile: string, from: number, to: number) => `${profile}:${from}:${to}`
export const getGeometry = (k: string) => geometry.get(k)

export function displayed(s: Pick<Store, 'state' | 'preview'>): { plan: Plan; evaluated: EvaluatedPlan } | null {
  if (s.preview) return s.preview
  if (s.state) return { plan: s.state.plan, evaluated: s.state.evaluated }
  return null
}

async function fetchGeometries(sessionId: string, ev: EvaluatedPlan, session: SessionView, bump: () => void) {
  const prof = new Map(session.problem.vehicles.map((v) => [v.id, v.profile]))
  const want: LegKey[] = []
  for (const r of ev.routes) {
    const profile = prof.get(r.vehicle_id)
    if (!profile) continue
    for (const l of r.legs) {
      const k = legKey(profile, l.from_location, l.to_location)
      if (geometry.has(k) || inflight.has(k)) continue
      inflight.add(k)
      want.push({ profile, from: l.from_location, to: l.to_location })
    }
  }
  for (let i = 0; i < want.length; i += 400) {
    const chunk = want.slice(i, i + 400)
    try {
      const res = await api.geometries(sessionId, chunk)
      for (const g of res.geometries) geometry.set(legKey(g.profile, g.from, g.to), g.coords as [number, number][])
    } catch {
      /* straight lines stay */
    } finally {
      for (const l of chunk) inflight.delete(legKey(l.profile, l.from, l.to))
    }
    bump()
  }
}

// ---------------------------------------------------------------- messages

export function constraintMessage(c: ConstraintError, state: PlanState | null): string {
  const frozen = state?.shift.frozen_at
  const args = { job: c.job_id ?? '', vehicle: c.vehicle_id ?? '', time: frozen != null ? hhmm(frozen) : '' }
  return isKey(c.rule) ? t(c.rule as Key, args) : c.rule
}

export function errorText(e: unknown, state: PlanState | null): string {
  if (e instanceof ApiError) {
    if (e.code === 'constraint_violated' && e.detail) return constraintMessage(e.detail as ConstraintError, state)
    if (e.code === 'network') return t('network_error')
    if (e.code === 'busy') return t('busy')
    return e.message
  }
  return String(e)
}

const capKey: Record<string, Key> = {
  resequence: 'cap_resequence',
  mid_shift: 'cap_mid_shift',
  pins: 'cap_pins',
  global: 'cap_global',
  regional: 'cap_regional',
}

export function summary(before: Kpis, after: Kpis, applied: boolean): string {
  if (!applied) return t('kept')
  const parts = [t('applied')]
  if (before.total_cost > 0) parts.push(t('cost_delta', { d: pct(after.total_cost / before.total_cost - 1) }))
  if (before.vehicles_used !== after.vehicles_used)
    parts.push(t('vehicles_delta', { a: before.vehicles_used, b: after.vehicles_used }))
  if (before.co2_kg > 0) parts.push(t('co2_delta', { d: pct(after.co2_kg / before.co2_kg - 1) }))
  return parts.join(' · ')
}

// ---------------------------------------------------------------- persistence of UI toggles

const savedToggles = (() => {
  try {
    return JSON.parse(localStorage.getItem('vienna.toggles') ?? '{}') as Partial<UiState>
  } catch {
    return {}
  }
})()

const sessionKey = (scenario: string) => `vienna.session.${scenario}`
let events: EventSource | null = null
let toastId = 0

export const useStore = create<Store>((set, get) => {
  const bump = () => set((s) => ({ geomVersion: s.geomVersion + 1 }))

  const adopt = (state: PlanState) => {
    set({ state, preview: null, pending: null })
    const { session } = get()
    if (session) void fetchGeometries(session.session_id, state.evaluated, session, bump)
  }

  const adoptSession = (v: SessionView) => {
    set({ session: v, state: v.state, preview: null, run: null, pending: null })
    localStorage.setItem(sessionKey(v.scenario.id), v.session_id)
    localStorage.setItem('vienna.session', v.session_id)
    localStorage.setItem('vienna.scenario', v.scenario.id)
    const ui = get().ui
    const names = v.solvers.map((s) => s.name)
    if (!ui.engine || !names.includes(ui.engine)) {
      set({ ui: { ...ui, engine: names.includes('vrp-core') ? 'vrp-core' : (names[0] ?? null) } })
    }
    void fetchGeometries(v.session_id, v.state.evaluated, v, bump)
    if (v.active_run) subscribe(v.active_run)
  }

  const fail = (e: unknown) => {
    const st = get().state
    if (e instanceof ApiError && e.code === 'stale_state') {
      get().toast(t('stale'), 'warn')
      const s = get().session
      if (s) void api.getSession(s.session_id).then(adoptSession)
      return
    }
    get().toast(errorText(e, st), 'bad')
  }

  const subscribe = (info: RunInfo) => {
    events?.close()
    set({ run: { info, queued: null, started: null, ticks: [], t0: performance.now(), previews: 0 } })
    const s = get().session
    if (!s) return
    const es = new EventSource(api.eventsUrl(s.session_id, info.run_id))
    events = es
    const upd = (f: (r: RunUi) => RunUi) => set((st) => (st.run ? { run: f(st.run) } : {}))
    es.onopen = () => upd((r) => ({ ...r, ticks: [] }))
    es.addEventListener('queued', (m) => {
      const q = JSON.parse((m as MessageEvent).data) as QueuedEvent
      upd((r) => ({ ...r, queued: q.position }))
    })
    es.addEventListener('started', (m) => {
      const st = JSON.parse((m as MessageEvent).data) as StartedEvent
      upd((r) => ({ ...r, queued: null, started: st, t0: performance.now() }))
      if (st.substituted_from && !info.mode.type.startsWith('resequence')) {
        const what = st.missing.map((c) => (capKey[c] ? t(capKey[c]) : c)).join(', ')
        get().toast(t('substituted', { from: st.substituted_from, what, to: st.solver }), 'warn')
      }
    })
    es.addEventListener('progress', (m) => {
      const tick = JSON.parse((m as MessageEvent).data) as ProgressTick
      upd((r) => ({ ...r, ticks: [...r.ticks.slice(-400), tick] }))
    })
    es.addEventListener('incumbent', (m) => {
      const inc = JSON.parse((m as MessageEvent).data) as IncumbentEvent
      set({ preview: inc })
      upd((r) => ({ ...r, previews: r.previews + 1 }))
      const sv = get().session
      if (sv) void fetchGeometries(sv.session_id, inc.evaluated, sv, bump)
    })
    es.addEventListener('completed', (m) => {
      const done = JSON.parse((m as MessageEvent).data) as CompletedEvent
      es.close()
      const before = get().state?.evaluated.kpis
      // one atomic update: no frame where the run is over but the old state is still shown
      set((st) => ({ run: null, state: done.state, preview: null, pending: null, runsDone: st.runsDone + 1 }))
      const sv = get().session
      if (sv) void fetchGeometries(sv.session_id, done.state.evaluated, sv, bump)
      if (before) get().toast(summary(before, done.state.evaluated.kpis, done.applied), done.applied ? 'ok' : 'info')
    })
    es.addEventListener('failed', (m) => {
      es.close()
      let msg = ''
      try {
        msg = (JSON.parse((m as MessageEvent).data) as { message: string }).message
      } catch {
        msg = '?'
      }
      set((st) => ({ run: null, preview: null, runsDone: st.runsDone + 1 }))
      get().toast(t('run_failed', { msg }), 'bad')
    })
  }

  return {
    session: null,
    state: null,
    preview: null,
    hover: null,
    selected: null,
    run: null,
    geomVersion: 0,
    pending: null,
    toasts: [],
    loading: true,
    about: null,
    runsDone: 0,
    ui: {
      engine: null,
      timeLimitMs: 10000,
      ticked: [],
      districts: savedToggles.districts ?? true,
      threeD: savedToggles.threeD ?? false,
      names: savedToggles.names ?? false,
      solo: null,
      rushMode: false,
      collapsed: {},
      unassignedOpen: true,
      aboutOpen: false,
    },

    boot: async () => {
      void api.health().then((h) => set({ about: h.about })).catch(() => undefined)
      const scenario = localStorage.getItem('vienna.scenario') ?? 'vienna-morning-wave'
      await get().loadScenario(scenario)
    },

    loadScenario: async (scenarioId) => {
      set({ loading: true, selected: null, hover: null })
      events?.close()
      const id = localStorage.getItem(sessionKey(scenarioId))
      try {
        let v: SessionView | null = null
        if (id) {
          try {
            v = await api.getSession(id)
          } catch (e) {
            if (!(e instanceof ApiError && e.status === 404)) throw e
          }
        }
        v ??= await api.createSession(scenarioId)
        adoptSession(v)
        set({ ui: { ...get().ui, ticked: [], solo: null } })
      } catch (e) {
        fail(e)
      } finally {
        set({ loading: false })
      }
    },

    edit: async (op, pendingKey) => {
      const { session, state, run } = get()
      if (!session || !state || run) return false
      set({ pending: pendingKey ?? null })
      try {
        adopt(await api.edit(session.session_id, state.seq, op))
        return true
      } catch (e) {
        set({ pending: null })
        fail(e)
        return false
      }
    },

    history: async (what) => {
      const { session, state, run } = get()
      if (!session || !state || run) return
      try {
        const next = await api[what](session.session_id, state.seq)
        if (next.problem_rev !== state.problem_rev) {
          // the problem revision changed (undo across an injection): reload the problem
          adoptSession(await api.getSession(session.session_id))
        } else adopt(next)
      } catch (e) {
        fail(e)
      }
    },

    optimize: async (kind) => {
      const { session, state, ui, run } = get()
      if (!session || !state || run) return
      let mode: SolveMode
      let solver: string | null = ui.engine
      if (kind === 'global') mode = { type: 'global' }
      else if (kind === 'regional') mode = { type: 'regional', vehicle_ids: ui.ticked }
      else {
        mode = { type: 'resequence', vehicle_ids: ui.ticked.length ? ui.ticked : null }
        solver = session.solvers.find((s) => s.capabilities.resequence)?.name ?? null
      }
      try {
        const info = await api.solve(session.session_id, state.seq, mode, ui.timeLimitMs, solver)
        subscribe(info)
      } catch (e) {
        fail(e)
      }
    },

    cancelRun: async () => {
      const { session, run } = get()
      if (!session || !run) return
      try {
        await api.cancel(session.session_id, run.info.run_id)
      } catch (e) {
        fail(e)
      }
    },

    freeze: async (at, breakdown) => {
      const { session, state, run } = get()
      if (!session || !state || run) return false
      try {
        adopt(await api.freeze(session.session_id, state.seq, Math.round(at), breakdown))
        return true
      } catch (e) {
        fail(e)
        return false
      }
    },

    inject: async (preset, lat, lon, at) => {
      const { session, state, run } = get()
      if (!session || !state || run) return false
      try {
        adoptSession(await api.inject(session.session_id, state.seq, preset, lat, lon, Math.round(at)))
        return true
      } catch (e) {
        fail(e)
        return false
      }
    },

    setHover: (hover) => {
      const h = get().hover
      if (JSON.stringify(h) !== JSON.stringify(hover)) set({ hover })
    },
    setSelected: (selected) => set({ selected }),
    setUi: (p) => {
      const ui = { ...get().ui, ...p }
      set({ ui })
      localStorage.setItem('vienna.toggles', JSON.stringify({ districts: ui.districts, threeD: ui.threeD, names: ui.names }))
    },
    toast: (text, tone = 'info') => {
      const id = ++toastId
      set((s) => ({ toasts: [...s.toasts.slice(-3), { id, text, tone }] }))
      setTimeout(() => get().dropToast(id), tone === 'bad' ? 6000 : 4000)
    },
    dropToast: (id) => set((s) => ({ toasts: s.toasts.filter((x) => x.id !== id) })),
  }
})

export const isEditable = (s: Store) => !s.run && !!s.state && !s.loading
