// Vienna map: basemap, routes, stops, depots, trucks, districts, 3D, names, rush-order clicks.
import { useEffect, useRef, useState } from 'react'
import * as maplibregl from 'maplibre-gl'
import type { GeoJSONSource, Map as MLMap, MapLayerMouseEvent } from 'maplibre-gl'
import { Protocol } from 'pmtiles'
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'
import type { FeatureCollection, Point, Polygon, MultiPolygon } from 'geojson'
import { BBOX, CENTER, FONT, buildStyle } from './style'
import { depotFeatures, pinPoint, routeFeatures, stopFeatures } from './features'
import { displayed, getGeometry, legKey, useStore } from '../store/store'
import { clockStore } from '../store/clock'
import { positionAt, loadAt, type LonLat } from '../playback/positionAt'
import { C, vehicleColor } from '../lib/colors'
import { useT, t } from '../i18n'
import { RushPopover } from '../components/RushPopover'
import { LayerControl } from '../components/LayerControl'

let protocolAdded = false

function sdfImage(draw: (g: CanvasRenderingContext2D, s: number) => void, size = 32): ImageData {
  const c = document.createElement('canvas')
  c.width = size
  c.height = size
  const g = c.getContext('2d')
  if (!g) return new ImageData(size, size)
  g.fillStyle = '#fff'
  g.strokeStyle = '#fff'
  draw(g, size)
  return g.getImageData(0, 0, size, size)
}

const arrow = () =>
  sdfImage((g, s) => {
    g.beginPath()
    g.moveTo(s * 0.25, s * 0.2)
    g.lineTo(s * 0.8, s * 0.5)
    g.lineTo(s * 0.25, s * 0.8)
    g.lineTo(s * 0.4, s * 0.5)
    g.closePath()
    g.fill()
  }, 24)

const diamond = () =>
  sdfImage((g, s) => {
    g.beginPath()
    g.moveTo(s / 2, 2)
    g.lineTo(s - 2, s / 2)
    g.lineTo(s / 2, s - 2)
    g.lineTo(2, s / 2)
    g.closePath()
    g.fill()
  }, 28)

const truck = () =>
  sdfImage((g, s) => {
    // arrow-shaped marker pointing up (north), rotated by bearing
    g.beginPath()
    g.moveTo(s / 2, 2)
    g.lineTo(s - 5, s - 4)
    g.lineTo(s / 2, s - 10)
    g.lineTo(5, s - 4)
    g.closePath()
    g.fill()
  }, 30)

function centroid(geom: Polygon | MultiPolygon): [number, number] {
  const rings = geom.type === 'Polygon' ? [geom.coordinates[0] ?? []] : geom.coordinates.map((p) => p[0] ?? [])
  let best: [number, number] = [0, 0]
  let bestArea = -1
  for (const ring of rings) {
    let a = 0
    let cx = 0
    let cy = 0
    for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
      const p = ring[i] as number[]
      const q = ring[j] as number[]
      const f = (q[0] ?? 0) * (p[1] ?? 0) - (p[0] ?? 0) * (q[1] ?? 0)
      a += f
      cx += ((q[0] ?? 0) + (p[0] ?? 0)) * f
      cy += ((q[1] ?? 0) + (p[1] ?? 0)) * f
    }
    if (Math.abs(a) > bestArea && a !== 0) {
      bestArea = Math.abs(a)
      best = [cx / (3 * a), cy / (3 * a)]
    }
  }
  return best
}

const empty: FeatureCollection = { type: 'FeatureCollection', features: [] }

function addOverlays(map: MLMap) {
  map.addImage('vd-arrow', arrow(), { sdf: true })
  map.addImage('vd-diamond', diamond(), { sdf: true })
  map.addImage('vd-truck', truck(), { sdf: true })
  for (const id of ['routes', 'stops', 'depots', 'trucks', 'districts', 'district-labels'])
    map.addSource(id, { type: 'geojson', data: empty, promoteId: id === 'stops' ? 'job_id' : undefined })
  map.addLayer({ id: 'district-lines', type: 'line', source: 'districts', paint: { 'line-color': C.districtLine, 'line-width': 1, 'line-dasharray': [3, 2] } })
  map.addLayer({
    id: 'district-numbers', type: 'symbol', source: 'district-labels',
    layout: { 'text-field': ['get', 'label'], 'text-font': FONT, 'text-size': 13, 'text-allow-overlap': false },
    paint: { 'text-color': C.districtNum, 'text-halo-color': C.bg, 'text-halo-width': 1.5 },
  })
  const soloOpacity = (full: number): maplibregl.ExpressionSpecification =>
    ['case', ['==', ['global-state', 'solo'], ''], full, ['==', ['get', 'vehicle_id'], ['global-state', 'solo']], full, full * 0.12]
  map.addLayer({ id: 'route-casing', type: 'line', source: 'routes', layout: { 'line-join': 'round', 'line-cap': 'round' }, paint: { 'line-color': C.bg, 'line-width': 6, 'line-opacity': soloOpacity(0.9) } })
  map.addLayer({
    id: 'route-line', type: 'line', source: 'routes', filter: ['!', ['get', 'dashed']],
    layout: { 'line-join': 'round', 'line-cap': 'round' },
    paint: { 'line-color': ['get', 'color'], 'line-width': ['case', ['boolean', ['feature-state', 'hover'], false], 4.5, 3], 'line-opacity': soloOpacity(1), 'line-opacity-transition': { duration: 150 } },
  })
  map.addLayer({
    id: 'route-line-dashed', type: 'line', source: 'routes', filter: ['get', 'dashed'],
    layout: { 'line-join': 'round' },
    paint: { 'line-color': ['get', 'color'], 'line-width': 3, 'line-dasharray': [2, 1.4], 'line-opacity': soloOpacity(1), 'line-opacity-transition': { duration: 150 } },
  })
  map.addLayer({
    id: 'route-arrows', type: 'symbol', source: 'routes',
    layout: { 'symbol-placement': 'line', 'symbol-spacing': 90, 'icon-image': 'vd-arrow', 'icon-size': 0.55, 'icon-allow-overlap': true, 'icon-rotation-alignment': 'map' },
    paint: { 'icon-color': ['get', 'color'], 'icon-opacity': soloOpacity(0.95) },
  })
  const stopVisible: maplibregl.ExpressionSpecification =
    ['any', ['==', ['global-state', 'solo'], ''], ['==', ['get', 'vehicle_id'], ['global-state', 'solo']], ['!', ['get', 'assigned']]]
  map.addLayer({
    id: 'stop-halo', type: 'circle', source: 'stops', filter: ['all', ['get', 'violated'], stopVisible],
    paint: { 'circle-radius': 14, 'circle-color': 'rgba(239,68,68,0.25)', 'circle-stroke-color': C.bad, 'circle-stroke-width': 2 },
  })
  map.addLayer({
    id: 'stop-lock', type: 'circle', source: 'stops', filter: ['all', ['get', 'locked'], stopVisible],
    paint: { 'circle-radius': 12.5, 'circle-color': 'rgba(0,0,0,0)', 'circle-stroke-color': C.locked, 'circle-stroke-width': 2 },
  })
  map.addLayer({
    id: 'stop-rush', type: 'circle', source: 'stops', filter: ['get', 'rush'],
    paint: { 'circle-radius': ['case', ['boolean', ['feature-state', 'pulse'], false], 22, 12.5], 'circle-color': 'rgba(0,0,0,0)', 'circle-stroke-color': C.rush, 'circle-stroke-width': 2, 'circle-radius-transition': { duration: 600 } },
  })
  const dim: maplibregl.ExpressionSpecification =
    ['case', ['boolean', ['feature-state', 'served'], false], 0.5, ['get', 'locked'], 0.55, 1]
  map.addLayer({
    id: 'stops', type: 'circle', source: 'stops', filter: stopVisible,
    paint: {
      'circle-radius': 9,
      'circle-color': ['case', ['get', 'assigned'], ['get', 'color'], '#334155'],
      'circle-opacity': dim,
      'circle-stroke-color': ['case', ['boolean', ['feature-state', 'selected'], false], '#ffffff', ['boolean', ['feature-state', 'hover'], false], '#E2E8F0', C.bg],
      'circle-stroke-width': ['case', ['boolean', ['feature-state', 'selected'], false], 2.5, ['boolean', ['feature-state', 'hover'], false], 2, 1.5],
      'circle-stroke-opacity': dim,
    },
  })
  map.addLayer({
    id: 'stop-numbers', type: 'symbol', source: 'stops', filter: ['all', ['get', 'assigned'], stopVisible],
    layout: { 'text-field': ['to-string', ['get', 'seq']], 'text-font': FONT, 'text-size': 10.5, 'text-allow-overlap': true, 'text-ignore-placement': true },
    paint: { 'text-color': C.bg, 'text-opacity': dim },
  })
  map.addLayer({
    id: 'stop-pin', type: 'circle', source: 'stops', filter: ['all', ['get', 'pinned'], stopVisible],
    paint: { 'circle-radius': 3, 'circle-color': C.pin, 'circle-translate': [7, -7], 'circle-stroke-color': C.bg, 'circle-stroke-width': 1 },
  })
  map.addLayer({
    id: 'stop-names', type: 'symbol', source: 'stops', minzoom: 14, filter: stopVisible,
    layout: { visibility: 'none', 'text-field': ['get', 'name'], 'text-font': FONT, 'text-size': 11, 'text-anchor': 'left', 'text-offset': [1.3, 0], 'text-optional': true },
    paint: { 'text-color': C.text, 'text-halo-color': C.bg, 'text-halo-width': 1.5 },
  })
  map.addLayer({
    id: 'depots', type: 'symbol', source: 'depots',
    layout: { 'icon-image': 'vd-diamond', 'icon-size': 0.75, 'icon-allow-overlap': true, 'text-field': ['get', 'name'], 'text-font': FONT, 'text-size': 10.5, 'text-offset': [0, 1.4], 'text-anchor': 'top', 'text-optional': true },
    paint: { 'icon-color': C.reload, 'icon-halo-color': C.bg, 'icon-halo-width': 2, 'text-color': C.text2, 'text-halo-color': C.bg, 'text-halo-width': 1.5 },
  })
  map.addLayer({
    id: 'trucks', type: 'symbol', source: 'trucks',
    layout: { 'icon-image': 'vd-truck', 'icon-size': 0.8, 'icon-rotate': ['get', 'bearing'], 'icon-rotation-alignment': 'map', 'icon-allow-overlap': true, 'icon-ignore-placement': true, 'text-field': ['case', ['get', 'disabled'], '⚠', ''], 'text-font': FONT, 'text-size': 13, 'text-offset': [0, -1.4], 'text-allow-overlap': true },
    paint: { 'icon-color': ['get', 'color'], 'icon-halo-color': C.bg, 'icon-halo-width': 2, 'icon-opacity': ['case', ['==', ['global-state', 'solo'], ''], 1, ['==', ['get', 'vehicle_id'], ['global-state', 'solo']], 1, 0.25], 'text-color': C.bad },
  })
}

export function MapPane() {
  const ref = useRef<HTMLDivElement>(null)
  const mapRef = useRef<MLMap | null>(null)
  const [ready, setReady] = useState(false)
  const [rush, setRush] = useState<{ lng: number; lat: number; x: number; y: number } | null>(null)
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null)
  const tr = useT()
  const rushMode = useStore((s) => s.ui.rushMode)
  const editable = useStore((s) => !s.run && !!s.state && !s.loading)

  // create the map once
  useEffect(() => {
    if (!ref.current) return
    if (!protocolAdded) {
      maplibregl.setWorkerUrl(workerUrl)
      const protocol = new Protocol()
      maplibregl.addProtocol('pmtiles', protocol.tile)
      protocolAdded = true
    }
    const origin = window.location.origin
    const map = new maplibregl.Map({
      container: ref.current,
      style: buildStyle(origin, true),
      center: CENTER,
      zoom: 11.3,
      minZoom: 9.5,
      maxZoom: 17,
      maxBounds: [BBOX[0] - 0.05, BBOX[1] - 0.05, BBOX[2] + 0.05, BBOX[3] + 0.05],
      attributionControl: false,
      dragRotate: false,
      pitchWithRotate: false,
      touchPitch: false,
      fadeDuration: 0,
    })
    map.touchZoomRotate.disableRotation()
    map.keyboard.disableRotation()
    mapRef.current = map
    map.on('load', () => {
      map.setGlobalStateProperty('solo', '')
      addOverlays(map)
      setReady(true)
      void fetch('/tiles/districts.geojson')
        .then((r) => (r.ok ? r.json() : null))
        .then((gj: FeatureCollection<Polygon | MultiPolygon> | null) => {
          if (!gj) return
          ;(map.getSource('districts') as GeoJSONSource).setData(gj)
          const labels: FeatureCollection<Point> = {
            type: 'FeatureCollection',
            features: gj.features.map((f) => ({ type: 'Feature', geometry: { type: 'Point', coordinates: centroid(f.geometry) }, properties: { label: String(f.properties?.district ?? '') } })),
          }
          ;(map.getSource('district-labels') as GeoJSONSource).setData(labels)
        })
        .catch(() => undefined)
    })
    if (new URLSearchParams(location.search).has('e2e')) {
      ;(window as unknown as { __vienna: Record<string, unknown> }).__vienna = {
        ...((window as unknown as { __vienna?: Record<string, unknown> }).__vienna ?? {}),
        map,
      }
    }
    return () => {
      map.remove()
      mapRef.current = null
    }
  }, [])

  // attribution (always visible) with the imprint link when one is configured
  const imprint = useStore((s) => s.about?.imprint_url ?? null)
  const imprintLabel = tr('about_imprint')
  useEffect(() => {
    const map = mapRef.current
    if (!map) return
    const ctrl = new maplibregl.AttributionControl({
      compact: false,
      customAttribution: imprint ? `<a href="${encodeURI(imprint)}" rel="noopener">${imprintLabel}</a>` : undefined,
    })
    map.addControl(ctrl, 'bottom-right')
    return () => {
      map.removeControl(ctrl)
    }
  }, [imprint, imprintLabel])

  // overlay data follows the store
  useEffect(() => {
    const map = mapRef.current
    if (!map || !ready) return
    let lastKey = ''
    const apply = () => {
      const s = useStore.getState()
      const d = displayed(s)
      if (!s.session || !d) return
      const key = `${s.state?.seq}:${s.preview ? 'p' + (s.run?.previews ?? 0) : ''}:${s.geomVersion}:${s.session.session_id}:${s.state?.problem_rev}`
      if (key === lastKey) return
      const isPreviewUpdate = !!s.preview && lastKey !== ''
      lastKey = key
      const p = s.session.problem
      ;(map.getSource('routes') as GeoJSONSource).setData(routeFeatures(p, d.evaluated))
      ;(map.getSource('stops') as GeoJSONSource).setData(stopFeatures(p, d.plan, d.evaluated, s.state?.shift.frozen_at ?? null, s.state?.shift.pinned ?? {}))
      ;(map.getSource('depots') as GeoJSONSource).setData(depotFeatures(p))
      if (isPreviewUpdate) {
        for (const id of ['route-line', 'route-line-dashed']) map.setPaintProperty(id, 'line-opacity', 0.35)
        requestAnimationFrame(() => {
          for (const id of ['route-line', 'route-line-dashed']) map.setPaintProperty(id, 'line-opacity', ['case', ['==', ['global-state', 'solo'], ''], 1, ['==', ['get', 'vehicle_id'], ['global-state', 'solo']], 1, 0.12])
        })
      }
      updateTrucks()
      servedState(true)
      // a freshly injected rush order pulses once in the rush accent colour
      const label = s.state?.label
      if (label?.key === 'inject' && label.args.job && pulsed !== `${s.state?.seq}:${label.args.job}`) {
        const job = label.args.job
        pulsed = `${s.state?.seq}:${job}`
        map.setFeatureState({ source: 'stops', id: job }, { pulse: true })
        setTimeout(() => map.setFeatureState({ source: 'stops', id: job }, { pulse: false }), 650)
      }
    }
    let pulsed = ''
    // trucks and served stops follow the clock
    let served = new Set<string>()
    const servedState = (force = false) => {
      const s = useStore.getState()
      const d = displayed(s)
      if (!d) return
      const c = clockStore.getState().clock
      const now = new Set<string>()
      for (const r of d.evaluated.routes) for (const a of r.activities) if (a.kind.type === 'stop' && a.end <= c) now.add(a.kind.job_id)
      if (!force && now.size === served.size && [...now].every((x) => served.has(x))) return
      for (const j of served) if (!now.has(j)) map.setFeatureState({ source: 'stops', id: j }, { served: false })
      for (const j of now) map.setFeatureState({ source: 'stops', id: j }, { served: true })
      served = now
    }
    const updateTrucks = () => {
      const s = useStore.getState()
      const d = displayed(s)
      if (!s.session || !d) return
      const p = s.session.problem
      const c = clockStore.getState().clock
      const features = []
      for (const r of d.evaluated.routes) {
        if (!r.used) continue
        const v = p.vehicles.find((x) => x.id === r.vehicle_id)
        const depot = p.depots.find((x) => x.id === v?.depot_id)
        if (!v || !depot) continue
        const pos = positionAt(
          {
            route: r,
            depot: pinPoint(p, depot.location),
            point: (i) => pinPoint(p, i),
            geometry: (l) => getGeometry(legKey(v.profile, l.from_location, l.to_location)) as LonLat[] | undefined,
          },
          c,
        )
        if (pos.status === 'depot' && (c < r.depart || c >= r.back)) continue
        features.push({
          type: 'Feature' as const,
          geometry: { type: 'Point' as const, coordinates: [pos.lon, pos.lat] },
          properties: {
            vehicle_id: r.vehicle_id, color: vehicleColor(v.color_index), bearing: pos.bearing, status: pos.status,
            disabled: pos.status === 'disabled', target: pos.activity?.kind.type === 'stop' ? pos.activity.kind.job_id : '',
            load: loadAt(r, c), label: v.label,
          },
        })
      }
      ;(map.getSource('trucks') as GeoJSONSource).setData({ type: 'FeatureCollection', features })
    }
    apply()
    const unsub = useStore.subscribe(apply)
    let lastClock = -1
    const unsubClock = clockStore.subscribe((cs) => {
      if (Math.abs(cs.clock - lastClock) < 0.5) return
      lastClock = cs.clock
      updateTrucks()
      servedState()
    })
    return () => {
      unsub()
      unsubClock()
    }
  }, [ready])

  // hover / selection feature-state, solo, toggles
  useEffect(() => {
    const map = mapRef.current
    if (!map || !ready) return
    let prevHover: string | null = null
    let prevSel: string | null = null
    const sync = () => {
      const s = useStore.getState()
      const h = s.hover?.kind === 'stop' ? s.hover.jobId : null
      const sel = s.selected?.kind === 'stop' ? s.selected.jobId : null
      if (prevHover !== h) {
        if (prevHover) map.setFeatureState({ source: 'stops', id: prevHover }, { hover: false })
        if (h) map.setFeatureState({ source: 'stops', id: h }, { hover: true })
        prevHover = h
      }
      if (prevSel !== sel) {
        if (prevSel) map.setFeatureState({ source: 'stops', id: prevSel }, { selected: false })
        if (sel) map.setFeatureState({ source: 'stops', id: sel }, { selected: true })
        prevSel = sel
      }
      map.setGlobalStateProperty('solo', s.ui.solo ?? '')
      const vis = (on: boolean) => (on ? 'visible' : 'none')
      for (const id of ['district-lines', 'district-numbers']) map.setLayoutProperty(id, 'visibility', vis(s.ui.districts))
      map.setLayoutProperty('stop-names', 'visibility', vis(s.ui.names))
      map.getCanvas().style.cursor = s.ui.rushMode ? 'crosshair' : ''
    }
    sync()
    return useStore.subscribe(sync)
  }, [ready])

  // 3D
  const threeD = useStore((s) => s.ui.threeD)
  useEffect(() => {
    const map = mapRef.current
    if (!map || !ready) return
    if (threeD) {
      if (!map.getLayer('buildings-3d') && map.getSource('protomaps')) {
        map.addLayer(
          {
            id: 'buildings-3d', type: 'fill-extrusion', source: 'protomaps', 'source-layer': 'buildings', minzoom: 13,
            paint: { 'fill-extrusion-color': '#16213a', 'fill-extrusion-height': ['coalesce', ['get', 'height'], 10], 'fill-extrusion-opacity': 0.6 },
          },
          'district-lines',
        )
      }
      map.dragRotate.enable()
      map.touchZoomRotate.enableRotation()
      map.easeTo({ pitch: 50, duration: 200 })
    } else {
      if (map.getLayer('buildings-3d')) map.removeLayer('buildings-3d')
      map.dragRotate.disable()
      map.touchZoomRotate.disableRotation()
      map.easeTo({ pitch: 0, bearing: 0, duration: 200 })
    }
  }, [threeD, ready])

  // fit to the selected vehicle, pan to a selected stop outside the viewport
  useEffect(() => {
    const map = mapRef.current
    if (!map || !ready) return
    let prev = ''
    return useStore.subscribe((s) => {
      const key = JSON.stringify(s.selected)
      if (key === prev) return
      prev = key
      const d = displayed(s)
      if (!d || !s.session) return
      const p = s.session.problem
      if (s.selected?.kind === 'vehicle') {
        const vid = s.selected.vehicleId
        const r = d.evaluated.routes.find((x) => x.vehicle_id === vid)
        const v = p.vehicles.find((x) => x.id === vid)
        if (!r || !v || !r.used) return
        const b = new maplibregl.LngLatBounds()
        for (const l of r.legs) {
          const g = getGeometry(legKey(v.profile, l.from_location, l.to_location)) ?? [pinPoint(p, l.from_location), pinPoint(p, l.to_location)]
          for (const c of g) b.extend(c as [number, number])
        }
        if (!b.isEmpty()) map.fitBounds(b, { padding: 60, duration: 400, maxZoom: 15 })
      } else if (s.selected?.kind === 'stop') {
        const jobId = s.selected.jobId
        const j = p.jobs.find((x) => x.id === jobId)
        if (!j) return
        const pt = pinPoint(p, j.location)
        if (!map.getBounds().contains(pt)) map.panTo(pt, { duration: 300 })
      }
    })
  }, [ready])

  // pointer interaction
  useEffect(() => {
    const map = mapRef.current
    if (!map || !ready) return
    const onMove = (e: MapLayerMouseEvent) => {
      const f = e.features?.[0]
      const id = f?.properties?.job_id as string | undefined
      useStore.getState().setHover(id ? { kind: 'stop', jobId: id } : null)
      map.getCanvas().style.cursor = useStore.getState().ui.rushMode ? 'crosshair' : id ? 'pointer' : ''
    }
    const onLeave = () => useStore.getState().setHover(null)
    const onTruck = (e: MapLayerMouseEvent) => {
      const f = e.features?.[0]
      if (!f) return setTip(null)
      const pr = f.properties as Record<string, string | number | boolean>
      const s = useStore.getState()
      const job = s.session?.problem.jobs.find((j) => j.id === pr.target)
      const st = String(pr.status)
      const where =
        st === 'driving' && job ? t('en_route_to', { name: job.customer_name })
        : st === 'service' && job ? t('status_service', { name: job.customer_name })
        : st === 'waiting' && job ? t('status_waiting', { name: job.customer_name })
        : st === 'break' ? t('status_break') : st === 'reload' ? t('status_reload')
        : st === 'disabled' ? t('status_disabled') : t('status_depot')
      setTip({ x: e.point.x, y: e.point.y, text: `${pr.vehicle_id} · ${where} · ${t('on_board_load', { n: Number(pr.load) })}` })
    }
    const onClick = (e: maplibregl.MapMouseEvent) => {
      const s = useStore.getState()
      if (s.ui.rushMode) {
        setRush({ lng: e.lngLat.lng, lat: e.lngLat.lat, x: e.point.x, y: e.point.y })
        return
      }
      const f = map.queryRenderedFeatures(e.point, { layers: ['stops'] })[0]
      const id = f?.properties?.job_id as string | undefined
      if (id) s.setSelected({ kind: 'stop', jobId: id })
    }
    map.on('mousemove', 'stops', onMove)
    map.on('mouseleave', 'stops', onLeave)
    map.on('mousemove', 'trucks', onTruck)
    map.on('mouseleave', 'trucks', () => setTip(null))
    map.on('click', onClick)
    return () => {
      map.off('mousemove', 'stops', onMove)
      map.off('mouseleave', 'stops', onLeave)
      map.off('mousemove', 'trucks', onTruck)
      map.off('click', onClick)
    }
  }, [ready])

  return (
    <div className="relative h-full w-full" data-testid="map-pane">
      <div ref={ref} style={{ width: "100%", height: "100%" }} />
      <LayerControl />
      <button
        className="btn absolute left-2 top-2 z-10 h-[24px] text-[11px]"
        aria-pressed={rushMode}
        style={rushMode ? { borderColor: 'var(--rush)', color: 'var(--rush)', background: '#2a2110' } : undefined}
        disabled={!editable}
        onClick={() => useStore.getState().setUi({ rushMode: !rushMode })}
        data-testid="rush-toggle"
      >
        ＋ {tr('rush_order')}
      </button>
      {rushMode && !rush && (
        <div className="absolute left-1/2 top-3 -translate-x-1/2 pill pill-rush" style={{ height: 22, fontSize: 12 }}>
          {tr('rush_hint')}
        </div>
      )}
      {rush && <RushPopover at={rush} onClose={() => setRush(null)} />}
      {tip && (
        <div className="pointer-events-none absolute z-10 rounded px-2 py-1 text-[11.5px]" style={{ left: tip.x + 12, top: tip.y + 12, background: C.elev, border: `1px solid ${C.line}` }}>
          {tip.text}
        </div>
      )}
    </div>
  )
}
