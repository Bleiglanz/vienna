import { describe, expect, it } from 'vitest'
import { along, positionAt, type LonLat } from './positionAt'
import type { Activity, EvaluatedRoute, Leg } from '../types/generated'

const Z = { weight_kg: 0, crates: 0, pallets: 0 }
const pts: LonLat[] = [[16.30, 48.20], [16.32, 48.20], [16.32, 48.22]]
const act = (kind: Activity['kind'], i: number, arrival: number, start: number, end: number): Activity => ({
  kind, item_index: i, trip: 0, locked: false, arrival, wait: start - arrival, start, end,
  load_after: Z, drive_since_break_s: 0, violations: [],
})
const leg = (from: number, to: number, depart: number, arrive: number): Leg => ({
  from_location: from, to_location: to, trip: 0, depart, arrive, distance_m: 1000, duration_s: arrive - depart,
})
// depot 0 → stop at 1 (600–900, waits from 600 to 700) → break → reload at depot → stop 2 → home
const route: EvaluatedRoute = {
  vehicle_id: 'T1', used: true, disabled_at: null, depart: 0, back: 4000, trips: 2,
  distance_m: 0, driving_s: 0, waiting_s: 0, service_s: 0, break_s: 0, reload_s: 0, max_drive_since_break_s: 0,
  cost: 0, co2_kg: 0, start_load: Z, peak_load: Z, violations: [],
  activities: [
    act({ type: 'stop', job_id: 'A', seq: 1 }, 0, 600, 700, 900),
    act({ type: 'break' }, 1, 900, 900, 1500),
    act({ type: 'reload' }, 2, 2100, 2100, 2400),
    act({ type: 'stop', job_id: 'B', seq: 2 }, 3, 3000, 3000, 3300),
  ],
  legs: [leg(0, 1, 0, 600), leg(1, 0, 1500, 2100), leg(0, 2, 2400, 3000), leg(2, 0, 3300, 4000)],
}
const inp = {
  route,
  depot: pts[0] as LonLat,
  point: (i: number) => pts[i] as LonLat,
  geometry: (l: Leg) => (l.from_location === 0 && l.to_location === 1 ? [pts[0] as LonLat, [16.31, 48.20] as LonLat, pts[1] as LonLat] : undefined),
}

describe('positionAt', () => {
  it('is at the depot before departure and after return', () => {
    expect(positionAt({ ...inp, route: { ...route, depart: 100 } }, 50).status).toBe('depot')
    expect(positionAt(inp, 4100)).toMatchObject({ status: 'depot', lon: 16.30, lat: 48.20 })
  })
  it('interpolates along the polyline mid-leg', () => {
    const p = positionAt(inp, 300)
    expect(p.status).toBe('driving')
    expect(p.leg).toBe(0)
    expect(p.lon).toBeCloseTo(16.31, 6)
    expect(p.lat).toBeCloseTo(48.20, 6)
    expect(p.bearing).toBeCloseTo(90, 0)
  })
  it('uses a straight line while geometry is missing', () => {
    const p = positionAt(inp, 2700) // leg 0→2 at half
    expect(p.lon).toBeCloseTo(16.31, 6)
    expect(p.lat).toBeCloseTo(48.21, 6)
  })
  it('waits, then serves at the stop', () => {
    expect(positionAt(inp, 650)).toMatchObject({ status: 'waiting', lon: 16.32 })
    expect(positionAt(inp, 800)).toMatchObject({ status: 'service', lon: 16.32 })
  })
  it('takes the break where it is', () => {
    expect(positionAt(inp, 1000)).toMatchObject({ status: 'break', lon: 16.32, lat: 48.20 })
  })
  it('reloads at the depot', () => {
    expect(positionAt(inp, 2200)).toMatchObject({ status: 'reload', lon: 16.30, lat: 48.20 })
  })
  it('stays where it broke down', () => {
    const broken = { ...route, disabled_at: 300, back: 900 }
    const p = positionAt({ ...inp, route: broken }, 2000)
    expect(p.status).toBe('disabled')
    expect(p.lon).toBeCloseTo(16.31, 6)
  })
  it('along() clamps fractions', () => {
    expect(along(pts.slice(0, 2), 2).p).toEqual(pts[1])
  })
})
