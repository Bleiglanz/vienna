// Typed API client for /api/v1 (§5.5).
import type {
  ApiErrorBody, EditOp, GeometryResponse, Health, LegKey, PlanState, RunInfo, ScenarioInfo, SessionView, SolveMode,
} from '../types/generated'

export class ApiError extends Error {
  status: number
  code: string
  detail: unknown
  constructor(status: number, code: string, message: string, detail: unknown) {
    super(message)
    this.status = status
    this.code = code
    this.detail = detail
  }
}

async function req<T>(method: string, path: string, body?: unknown): Promise<T> {
  let r: Response
  try {
    r = await fetch(`/api/v1${path}`, {
      method,
      headers: body === undefined ? {} : { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch (e) {
    throw new ApiError(0, 'network', String(e), null)
  }
  const text = await r.text()
  let data: unknown = null
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    data = null
  }
  if (!r.ok) {
    const err = (data as ApiErrorBody | null)?.error
    throw new ApiError(r.status, err?.code ?? 'http_' + r.status, err?.message ?? r.statusText, err?.detail ?? null)
  }
  return data as T
}

const s = (id: string) => `/sessions/${id}`

export const api = {
  health: () => req<Health>('GET', '/health'),
  scenarios: () => req<ScenarioInfo[]>('GET', '/scenarios'),
  createSession: (scenario_id: string) => req<SessionView>('POST', '/sessions', { scenario_id }),
  getSession: (id: string) => req<SessionView>('GET', s(id)),
  edit: (id: string, base_seq: number, op: EditOp) => req<PlanState>('POST', `${s(id)}/edit`, { base_seq, op }),
  undo: (id: string, base_seq: number) => req<PlanState>('POST', `${s(id)}/undo`, { base_seq }),
  redo: (id: string, base_seq: number) => req<PlanState>('POST', `${s(id)}/redo`, { base_seq }),
  reset: (id: string, base_seq: number) => req<PlanState>('POST', `${s(id)}/reset`, { base_seq }),
  freeze: (id: string, base_seq: number, at: number, breakdown_vehicle_id: string | null) =>
    req<PlanState>('POST', `${s(id)}/freeze`, { base_seq, at, breakdown_vehicle_id }),
  inject: (id: string, base_seq: number, preset: string, lat: number, lon: number, at: number) =>
    req<SessionView>('POST', `${s(id)}/inject`, { base_seq, preset, lat, lon, at }),
  geometries: (id: string, legs: LegKey[]) => req<GeometryResponse>('POST', `${s(id)}/geometries`, { legs }),
  solve: (id: string, base_seq: number, mode: SolveMode, time_limit_ms: number, solver: string | null) =>
    req<RunInfo>('POST', `${s(id)}/solve`, { base_seq, mode, time_limit_ms, solver }),
  cancel: (id: string, run: string) => req<null>('POST', `${s(id)}/runs/${run}/cancel`),
  eventsUrl: (id: string, run: string) => `/api/v1${s(id)}/runs/${run}/events`,
}
