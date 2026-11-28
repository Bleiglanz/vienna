import { expect, test, type Page } from '@playwright/test'
import { kpi, open, runVia, storeState } from './helpers'

const M2 = '../artifacts/m2'

async function clickMap(page: Page, lon: number, lat: number) {
  const pt = await page.evaluate(([x, y]) => {
    const map = (window as unknown as { __vienna: { map: { project: (p: [number, number]) => { x: number; y: number }; getContainer: () => HTMLElement } } }).__vienna.map
    const p = map.project([x as number, y as number])
    const r = map.getContainer().getBoundingClientRect()
    return { x: r.left + p.x, y: r.top + p.y }
  }, [lon, lat])
  await page.mouse.click(pt.x, pt.y)
}

test('M2: optimize, freeze with breakdown, rush order, re-optimize; scenarios 2 and 3', async ({ page }) => {
  test.setTimeout(240_000)
  const { errors } = await open(page)
  await page.getByTestId('time-limit').selectOption('5000')
  await runVia(page, 'optimize')
  await page.screenshot({ path: `${M2}/01-optimized.png` })

  // 09:15, freeze with a breakdown of an on-road vehicle
  await page.evaluate(() => (window as unknown as { __vienna: { clockApi: { set: (c: number) => void } } }).__vienna.clockApi.set(33300))
  await page.getByTestId('freeze-menu').click()
  await page.locator('[data-testid^="breakdown-"]').first().click()
  await expect(page.getByTestId('frozen-overlay')).toBeVisible()
  await page.screenshot({ path: `${M2}/02-frozen-breakdown.png` })

  // rush order by map click
  await page.getByTestId('rush-toggle').click()
  await clickMap(page, 16.3585, 48.2033)
  await page.getByTestId('preset-cafe_empties').click()
  await expect(page.locator('[data-testid="stop-row"][data-job="R01"]')).toBeVisible()
  await page.screenshot({ path: `${M2}/03-rush-order.png` })

  // optimize the residual problem
  await runVia(page, 'optimize')
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  expect(await storeState<number>(page, '(s) => s.state.plan.unassigned.length')).toBe(0)
  await expect(page.getByTestId('unassigned-badge')).toHaveCount(0)
  await page.screenshot({ path: `${M2}/04-replanned.png` })

  // scenario 3 opens frozen with open orders
  await page.getByTestId('scenario-select').selectOption('mid-shift-disruption')
  await expect.poll(() => storeState<string>(page, '(s) => s.session?.scenario.id')).toBe('mid-shift-disruption')
  expect(await storeState<number | null>(page, '(s) => s.state.shift.frozen_at')).toBe(33300)
  expect(await storeState<number>(page, '(s) => s.state.plan.unassigned.length')).toBeGreaterThanOrEqual(4)
  await expect(page.getByTestId('frozen-overlay')).toBeVisible()
  await page.screenshot({ path: `${M2}/05-scenario3-open.png` })
  await runVia(page, 'optimize')
  expect(await storeState<number>(page, '(s) => s.state.plan.unassigned.length')).toBe(0)
  await page.screenshot({ path: `${M2}/06-scenario3-solved.png` })

  // scenario 2: some vehicle drives two trips after optimizing
  await page.getByTestId('scenario-select').selectOption('innere-stadt-crunch')
  await expect.poll(() => storeState<string>(page, '(s) => s.session?.scenario.id')).toBe('innere-stadt-crunch')
  await runVia(page, 'optimize')
  const multi = await storeState<number>(page, '(s) => s.state.evaluated.routes.filter((r) => r.trips >= 2).length')
  expect(multi).toBeGreaterThanOrEqual(1)
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  await page.screenshot({ path: `${M2}/07-scenario2-reloads.png` })
  expect(errors).toEqual([])
})
