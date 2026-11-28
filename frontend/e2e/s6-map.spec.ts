import { expect, test } from '@playwright/test'
import { ART, open } from './helpers'

test('S6 map renders the plan offline', async ({ page }) => {
  const { errors, foreign } = await open(page)
  const counts = await page.evaluate(() => {
    const v = (window as unknown as { __vienna: { map: { getSource: (id: string) => { _data?: { features?: unknown[] }; serialize: () => { data: { features: unknown[] } } } ; querySourceFeatures: (s: string, o: object) => unknown[]; queryRenderedFeatures: (o?: object) => { layer: { id: string } }[] }; store: { getState: () => { state: { evaluated: { routes: { legs: unknown[] }[] } } } } } }).__vienna
    const legs = v.store.getState().state.evaluated.routes.reduce((n, r) => n + r.legs.length, 0)
    const routes = (v.map.getSource('routes').serialize().data.features ?? []).length
    const basemap = v.map.queryRenderedFeatures().filter((f) => f.layer.id.startsWith('roads_')).length
    return { legs, routes, basemap }
  })
  expect(counts.routes).toBe(counts.legs)
  expect(counts.basemap).toBeGreaterThan(0)
  await page.screenshot({ path: `${ART}/s6-map.png` })
  expect(errors).toEqual([])
  expect(foreign).toEqual([])
})
