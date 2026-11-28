import { expect, test } from '@playwright/test'
import { ART, center, dragTo, kpi, open, storeState } from './helpers'

type Items = { type: string; job_id?: string }[]
const routeItems = (page: import('@playwright/test').Page, v: string) =>
  storeState<Items>(page, `(s) => s.state.plan.routes.find((r) => r.vehicle_id === '${v}').items`)

test('S7 tree, drag-and-drop, Gantt and KPIs', async ({ page }) => {
  const { errors } = await open(page)
  await expect(page.getByTestId('stop-row')).toHaveCount(36)
  await page.screenshot({ path: `${ART}/s7-baseline.png` })
  const baseCost = await kpi(page, 'kpi-cost')

  // 1. first stop of T1 → index 2 of T2 (pointer drag)
  const t1 = page.getByTestId('card-T1').getByTestId('stop-row')
  const moved = await t1.first().getAttribute('data-job')
  const t2rows = page.getByTestId('card-T2').getByTestId('stop-row')
  await dragTo(page, await center(page, t1.first()), await center(page, t2rows.nth(2)))
  await expect.poll(async () => (await routeItems(page, 'T2'))[2]?.job_id).toBe(moved)

  // 2. an inner_gastro stop (needs the inner-city permit) onto T1 → MissingSkill everywhere
  const breachesBefore = await kpi(page, 'kpi-breaches')
  const owner = await storeState<string>(page, `(s) => s.state.plan.routes.find((r) => r.items.some((i) => i.job_id === 'C01')).vehicle_id`)
  for (const v of ['T2', 'T3', 'V1', 'V2', 'V3']) if (v !== owner) await page.getByTestId(`collapse-${v}`).click()
  const inner = page.locator('[data-testid="stop-row"][data-job="C01"]')
  await inner.scrollIntoViewIfNeeded()
  await dragTo(page, await center(page, inner), await center(page, page.getByTestId('card-T1').getByTestId('stop-row').last()))
  await expect.poll(async () => (await routeItems(page, 'T1')).some((i) => i.job_id === 'C01')).toBe(true)
  await expect(page.locator('[data-testid="stop-row"][data-job="C01"] [data-testid="violation-pill"]', { hasText: /Inner-city permit/ })).toHaveCount(1)
  await expect.poll(() => kpi(page, 'kpi-breaches')).toBeGreaterThan(breachesBefore)
  await expect(page.locator('[data-testid="gantt-block"][data-job="C01"] rect[stroke="#EF4444"]').first()).toBeVisible()
  const violatedOnMap = await page.evaluate(() => {
    const src = (window as unknown as { __vienna: { map: { getSource: (s: string) => { serialize: () => { data: { features: { properties: { job_id: string; violated: boolean } }[] } } } } } }).__vienna.map.getSource('stops')
    return src.serialize().data.features.find((f) => f.properties.job_id === 'C01')?.properties.violated
  })
  expect(violatedOnMap).toBe(true)
  await page.screenshot({ path: `${ART}/s7-violation.png` })

  // 3. a stop onto "New trip" of V1 → reload row, two trips
  for (const v of ['T1', 'T2', 'T3', 'V1', 'V2', 'V3']) {
    const card = page.getByTestId(`card-${v}`)
    const isOpen = (await card.getByTestId('stop-row').count()) > 0
    if ((v === 'V1' || v === 'V2') !== isOpen) await page.getByTestId(`collapse-${v}`).click()
  }
  await page.getByTestId('card-V1').scrollIntoViewIfNeeded()
  const v2stop = page.getByTestId('card-V2').getByTestId('stop-row').first()
  await dragTo(page, await center(page, v2stop), await center(page, page.getByTestId('new-trip-V1')))
  await expect(page.getByTestId('card-V1').getByTestId('reload-row')).toHaveCount(1)
  await expect(page.getByTestId('trips-V1')).toHaveText('2')
  await page.screenshot({ path: `${ART}/s7-new-trip.png` })

  // 4. undo × 3, redo, reset
  for (let i = 0; i < 3; i++) {
    await page.getByTestId('undo').click()
    await page.waitForTimeout(150)
  }
  await expect.poll(() => kpi(page, 'kpi-cost')).toBeCloseTo(baseCost, 2)
  await page.getByTestId('redo').click()
  await expect.poll(async () => (await routeItems(page, 'T2'))[2]?.job_id).toBe(moved)
  await page.getByTestId('reset').click()
  await expect.poll(() => kpi(page, 'kpi-cost')).toBeCloseTo(baseCost, 2)
  await expect(page.getByTestId('kpi-breaches').locator('[data-value]')).toHaveAttribute('data-value', String(await storeState<number>(page, '(s) => s.state.baseline_kpis.violation_count')))
  expect(errors).toEqual([])
})
