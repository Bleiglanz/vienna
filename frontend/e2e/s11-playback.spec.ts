import { expect, test } from '@playwright/test'
import { ART, open } from './helpers'

type V = {
  store: { getState: () => { state: { evaluated: { routes: { vehicle_id: string; legs: { depart: number; arrive: number; from_location: number; to_location: number }[] }[] } }; session: { problem: { vehicles: { id: string; profile: string }[] } } } }
  clockApi: { set: (c: number) => void; play: () => void; pause: () => void; speed: (s: number) => void }
  clock: { getState: () => { clock: number } }
  geometry: (k: string) => [number, number][] | undefined
  legKey: (p: string, a: number, b: number) => string
  map: { getSource: (s: string) => { serialize: () => { data: { features: { geometry: { coordinates: [number, number] }; properties: { vehicle_id: string } }[] } } } }
  renders: Record<string, number>
}

test('S11 playback follows the streets without React renders per frame', async ({ page }) => {
  const { errors } = await open(page)
  // a mid-leg time of T1's second leg
  const leg = await page.evaluate(() => {
    const v = (window as unknown as { __vienna: V }).__vienna
    const r = v.store.getState().state.evaluated.routes.find((x) => x.vehicle_id === 'T1')
    return r?.legs[1]
  })
  expect(leg).toBeTruthy()
  if (!leg) return
  // make sure the leg geometry is loaded, then set the clock to the middle of the leg
  await page.waitForFunction((l) => {
    const v = (window as unknown as { __vienna: V }).__vienna
    return !!v.geometry(v.legKey('truck', l.from_location, l.to_location))
  }, leg)
  const t = (leg.depart + leg.arrive) / 2
  await page.evaluate((c) => (window as unknown as { __vienna: V }).__vienna.clockApi.set(c), t)
  await page.waitForTimeout(300)
  const dist = await page.evaluate((l) => {
    const v = (window as unknown as { __vienna: V }).__vienna
    const truck = v.map.getSource('trucks').serialize().data.features.find((f) => f.properties.vehicle_id === 'T1')
    const g = v.geometry(v.legKey('truck', l.from_location, l.to_location)) ?? []
    if (!truck) return 1e9
    const [x, y] = truck.geometry.coordinates
    const k = Math.cos((48.2 * Math.PI) / 180) * 111_320
    let best = 1e9
    for (let i = 1; i < g.length; i++) {
      const a = g[i - 1] as [number, number]
      const b = g[i] as [number, number]
      const ax = a[0] * k, ay = a[1] * 111_320, bx = b[0] * k, by = b[1] * 111_320, px = x * k, py = y * 111_320
      const dx = bx - ax, dy = by - ay
      const len2 = dx * dx + dy * dy
      const u = len2 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len2)) : 0
      best = Math.min(best, Math.hypot(px - ax - u * dx, py - ay - u * dy))
    }
    return best
  }, leg)
  expect(dist).toBeLessThan(30)

  // playhead x matches the scale
  const ph = await page.getByTestId('playhead').evaluate((g) => g.getAttribute('transform'))
  const scale = await page.evaluate(() => {
    const st = (window as unknown as { __vienna: V }).__vienna
    return st.clock.getState().clock
  })
  expect(ph).toMatch(/translate\(/)
  const axis = await page.getByTestId('gantt-axis').boundingBox()
  const x = Number(/translate\(([-\d.]+)/.exec(ph ?? '')?.[1])
  const domain = await page.evaluate(() => {
    const p = (window as unknown as { __vienna: V }).__vienna.store.getState().session.problem as unknown as { vehicles: { shift: { start: number; end: number } }[] }
    return [Math.min(...p.vehicles.map((v) => v.shift.start)), Math.max(...p.vehicles.map((v) => v.shift.end))]
  })
  const expected = 64 + ((scale - (domain[0] ?? 0)) / ((domain[1] ?? 1) - (domain[0] ?? 0))) * (axis?.width ?? 0)
  expect(Math.abs(x - expected)).toBeLessThan(2)

  // play at 300× for one second; React must not re-render per frame
  const before = await page.evaluate(() => ({ ...(window as unknown as { __vienna: V }).__vienna.renders }))
  const c0 = await page.evaluate(() => {
    const v = (window as unknown as { __vienna: V }).__vienna
    v.clockApi.speed(300)
    v.clockApi.play()
    return v.clock.getState().clock
  })
  await page.waitForTimeout(1000)
  const c1 = await page.evaluate(() => {
    const v = (window as unknown as { __vienna: V }).__vienna
    v.clockApi.pause()
    return v.clock.getState().clock
  })
  const after = await page.evaluate(() => ({ ...(window as unknown as { __vienna: V }).__vienna.renders }))
  expect(c1 - c0).toBeGreaterThan(300 * 0.75)
  expect(c1 - c0).toBeLessThan(300 * 1.25 + 60)
  expect((after.app ?? 0) - (before.app ?? 0)).toBeLessThan(5)
  expect((after.gantt ?? 0) - (before.gantt ?? 0)).toBeLessThan(5)
  await page.screenshot({ path: `${ART}/s11-playback.png` })
  expect(errors).toEqual([])
})
