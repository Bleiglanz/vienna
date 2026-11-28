// GeoJSON for the overlay sources, built from the displayed plan (pure functions).
import type { Feature, FeatureCollection, LineString, Point } from 'geojson'
import type { EvaluatedPlan, Plan, ProblemView } from '../types/generated'
import { vehicleColor } from '../lib/colors'
import { getGeometry, legKey } from '../store/store'

export type Lines = FeatureCollection<LineString>
export type Points = FeatureCollection<Point>

export const pinPoint = (p: ProblemView, loc: number): [number, number] => {
  const l = p.locations[loc]
  return l ? [l.requested.lon, l.requested.lat] : [0, 0]
}

export function routeFeatures(p: ProblemView, ev: EvaluatedPlan): Lines {
  const veh = new Map(p.vehicles.map((v) => [v.id, v]))
  const features: Feature<LineString>[] = []
  for (const r of ev.routes) {
    const v = veh.get(r.vehicle_id)
    if (!v || !r.used) continue
    r.legs.forEach((l, i) => {
      const g = getGeometry(legKey(v.profile, l.from_location, l.to_location))
      const coords = g && g.length > 1 ? g : [pinPoint(p, l.from_location), pinPoint(p, l.to_location)]
      features.push({
        type: 'Feature',
        id: features.length,
        geometry: { type: 'LineString', coordinates: coords },
        properties: {
          vehicle_id: r.vehicle_id,
          color: vehicleColor(v.color_index),
          trip: l.trip,
          dashed: l.trip > 0,
          leg: i,
          straight: !g,
        },
      })
    })
  }
  return { type: 'FeatureCollection', features }
}

export function stopFeatures(p: ProblemView, plan: Plan, ev: EvaluatedPlan, frozenAt: number | null, pinned: Record<string, string> = {}): Points {
  const veh = new Map(p.vehicles.map((v) => [v.id, v]))
  const jobs = new Map(p.jobs.map((j) => [j.id, j]))
  const features: Feature<Point>[] = []
  for (const r of ev.routes) {
    const v = veh.get(r.vehicle_id)
    for (const a of r.activities) {
      if (a.kind.type !== 'stop') continue
      const j = jobs.get(a.kind.job_id)
      if (!j || !v) continue
      features.push({
        type: 'Feature',
        id: features.length,
        geometry: { type: 'Point', coordinates: pinPoint(p, j.location) },
        properties: {
          job_id: j.id,
          vehicle_id: r.vehicle_id,
          seq: a.kind.seq,
          color: vehicleColor(v.color_index),
          violated: a.violations.length > 0,
          locked: a.locked,
          kind: j.kind,
          name: j.customer_name,
          rush: j.kind === 'rush',
          assigned: true,
          end: a.end,
          frozen: frozenAt != null && a.locked,
          pinned: !!pinned[j.id],
        },
      })
    }
  }
  for (const id of plan.unassigned) {
    const j = jobs.get(id)
    if (!j) continue
    features.push({
      type: 'Feature',
      id: features.length,
      geometry: { type: 'Point', coordinates: pinPoint(p, j.location) },
      properties: {
        job_id: j.id, vehicle_id: '', seq: 0, color: '#64748B', violated: false, locked: false, kind: j.kind,
        name: j.customer_name, rush: j.kind === 'rush', assigned: false, end: 1e9, frozen: false, pinned: false,
      },
    })
  }
  return { type: 'FeatureCollection', features }
}

export function depotFeatures(p: ProblemView): Points {
  return {
    type: 'FeatureCollection',
    features: p.depots.map((d, i) => ({
      type: 'Feature',
      id: i,
      geometry: { type: 'Point', coordinates: pinPoint(p, d.location) },
      properties: { id: d.id, name: d.name },
    })),
  }
}
