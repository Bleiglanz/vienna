import { expect, test } from '@playwright/test'
import { ART, idle, open } from './helpers'

type M = {
  getLayoutProperty: (l: string, p: string) => string | undefined
  getLayer: (l: string) => unknown
  getPitch: () => number
  getCenter: () => { lng: number; lat: number }
  queryRenderedFeatures: (o: { layers: string[] }) => unknown[]
}
const map = <T>(page: import('@playwright/test').Page, f: string) =>
  page.evaluate((src) => new Function('m', `return (${src})(m)`)((window as unknown as { __vienna: { map: M } }).__vienna.map), f) as Promise<T>

test('S17 map extras: districts, 3D, names, fit to tour, solo', async ({ page }) => {
  const { errors } = await open(page)
  // districts: on by default, toggles off and on
  expect(await map<string>(page, "(m) => m.getLayoutProperty('district-lines', 'visibility') ?? 'visible'")).toBe('visible')
  await page.getByTestId('toggle-districts').click()
  expect(await map<string>(page, "(m) => m.getLayoutProperty('district-lines', 'visibility')")).toBe('none')
  await page.getByTestId('toggle-districts').click()
  expect(await map<string>(page, "(m) => m.getLayoutProperty('district-numbers', 'visibility')")).toBe('visible')
  // names
  await page.getByTestId('toggle-names').click()
  expect(await map<string>(page, "(m) => m.getLayoutProperty('stop-names', 'visibility')")).toBe('visible')
  // 3D
  await page.getByTestId('toggle-threeD').click()
  await expect.poll(() => map<number>(page, '(m) => m.getPitch()')).toBeGreaterThan(0)
  expect(await map<boolean>(page, "(m) => !!m.getLayer('buildings-3d')")).toBe(true)
  await idle(page)
  await page.screenshot({ path: `${ART}/s17-3d.png` })
  await page.getByTestId('toggle-threeD').click()
  await expect.poll(() => map<number>(page, '(m) => m.getPitch()')).toBe(0)
  // selecting a vehicle fits the map to its legs
  const c0 = await map<{ lng: number; lat: number }>(page, '(m) => m.getCenter()')
  await page.getByTestId('card-V2').locator('header').click()
  await expect.poll(async () => {
    const c = await map<{ lng: number; lat: number }>(page, '(m) => m.getCenter()')
    return Math.hypot(c.lng - c0.lng, c.lat - c0.lat)
  }).toBeGreaterThan(0.002)
  await idle(page)
  // solo: other tours' stops are hidden (their routes stay at 12 % opacity)
  const before = await map<number>(page, "(m) => m.queryRenderedFeatures({ layers: ['stops'] }).length")
  await page.getByTestId('solo-V2').click()
  await idle(page)
  const after = await map<number>(page, "(m) => m.queryRenderedFeatures({ layers: ['stops'] }).length")
  expect(after).toBeLessThan(before)
  await page.screenshot({ path: `${ART}/s17-solo.png` })
  expect(errors).toEqual([])
})
