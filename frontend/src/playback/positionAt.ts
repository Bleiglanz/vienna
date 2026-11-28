// Where is a vehicle at time t? Pure; memoises cumulative lengths per geometry (S11.4).
import type { Activity, EvaluatedRoute, Leg } from '../types/generated'

export type Status = 'depot' | 'driving' | 'waiting' | 'service' | 'break' | 'reload' | 'disabled'

export interface Position {
  lon: number
  lat: number
  bearing: number
  status: Status
  /** Activity being performed, or the leg's target activity while driving. */
  activity: Activity | null
  /** Index of the leg being driven. */
  leg: number | null
}

export type LonLat = [number, number]

const cum = new WeakMap<LonLat[], number[]>()

function lengths(g: LonLat[]): number[] {
  let c = cum.get(g)
  if (c) return c
  c = [0]
  const k = Math.cos((48.2 * Math.PI) / 180)
  for (let i = 1; i < g.length; i++) {
    const a = g[i - 1] as LonLat
    const b = g[i] as LonLat
    c.push((c[i - 1] ?? 0) + Math.hypot((b[0] - a[0]) * k, b[1] - a[1]))
  }
  cum.set(g, c)
  return c
}

export function bearingOf(a: LonLat, b: LonLat): number {
  const k = Math.cos((48.2 * Math.PI) / 180)
  const deg = (Math.atan2((b[0] - a[0]) * k, b[1] - a[1]) * 180) / Math.PI
  return (deg + 360) % 360
}

/** Point at `f ∈ [0, 1]` of the polyline's length, with the local bearing. */
export function along(g: LonLat[], f: number): { p: LonLat; bearing: number } {
  if (g.length === 0) return { p: [0, 0], bearing: 0 }
  if (g.length === 1) return { p: g[0] as LonLat, bearing: 0 }
  const c = lengths(g)
  const total = c[c.length - 1] ?? 0
  const target = Math.min(Math.max(f, 0), 1) * total
  let i = 1
  while (i < c.length - 1 && (c[i] ?? 0) < target) i++
  const a = g[i - 1] as LonLat
  const b = g[i] as LonLat
  const seg = (c[i] ?? 0) - (c[i - 1] ?? 0)
  const r = seg > 0 ? (target - (c[i - 1] ?? 0)) / seg : 0
  return { p: [a[0] + (b[0] - a[0]) * r, a[1] + (b[1] - a[1]) * r], bearing: bearingOf(a, b) }
}

export interface PositionInput {
  route: EvaluatedRoute
  depot: LonLat
  /** Location index → `[lon, lat]` of the pin. */
  point: (location: number) => LonLat
  /** Geometry of a leg, or `undefined` while it is not loaded (straight line then). */
  geometry: (leg: Leg) => LonLat[] | undefined
}

export function positionAt(inp: PositionInput, clock: number): Position {
  const { route, depot } = inp
  const at = (p: LonLat, status: Status, activity: Activity | null = null, bearing = 0): Position => ({
    lon: p[0], lat: p[1], bearing, status, activity, leg: null,
  })
  if (!route.used) return at(depot, 'depot')
  const disabled = route.disabled_at
  const t = disabled != null ? Math.min(clock, disabled) : clock
  const done = disabled != null && clock >= disabled
  if (t < route.depart || (disabled == null && t >= route.back)) return at(depot, 'depot')
  // driving?
  for (let i = 0; i < route.legs.length; i++) {
    const l = route.legs[i] as Leg
    if (t >= l.depart && t < l.arrive && l.arrive > l.depart) {
      const g = inp.geometry(l) ?? [inp.point(l.from_location), inp.point(l.to_location)]
      const { p, bearing } = along(g, (t - l.depart) / (l.arrive - l.depart))
      const target = route.activities.find((a) => a.arrival === l.arrive) ?? null
      return { lon: p[0], lat: p[1], bearing, status: done ? 'disabled' : 'driving', activity: target, leg: i }
    }
  }
  // where are we? the target of the last leg that has arrived
  let loc: LonLat = depot
  let lastBearing = 0
  for (const l of route.legs) {
    if (l.arrive <= t) {
      loc = inp.point(l.to_location)
      const g = inp.geometry(l)
      if (g && g.length > 1) lastBearing = bearingOf(g[g.length - 2] as LonLat, g[g.length - 1] as LonLat)
    }
  }
  const act = route.activities.find((a) => t >= a.arrival && t < a.end) ?? null
  if (done) return at(loc, 'disabled', act, lastBearing)
  if (!act) return at(loc, 'waiting', null, lastBearing)
  const status: Status =
    act.kind.type === 'break' ? 'break' : act.kind.type === 'reload' ? 'reload' : t < act.start ? 'waiting' : 'service'
  return at(loc, status, act, lastBearing)
}

/** Load after the last activity that has finished by `t` (or the start load). */
export function loadAt(route: EvaluatedRoute, t: number): number {
  let crates = route.start_load.crates
  for (const a of route.activities) if (a.end <= t) crates = a.load_after.crates
  return crates
}
