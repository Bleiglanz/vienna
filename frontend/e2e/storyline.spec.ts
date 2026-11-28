import { expect, test, type Page } from '@playwright/test'
import { idle, kpi, open, runVia, storeState } from './helpers'

const M3 = '../artifacts/m3'
const vehicleOf = (page: Page, job: string) =>
  storeState<string | null>(page, `(s) => s.state.plan.routes.find((r) => r.items.some((i) => i.job_id === '${job}'))?.vehicle_id ?? null`)

async function clickMap(page: Page, lon: number, lat: number) {
  const pt = await page.evaluate(([x, y]) => {
    const map = (window as unknown as { __vienna: { map: { project: (p: [number, number]) => { x: number; y: number }; getContainer: () => HTMLElement } } }).__vienna.map
    const p = map.project([x as number, y as number])
    const r = map.getContainer().getBoundingClientRect()
    return { x: r.left + p.x, y: r.top + p.y }
  }, [lon, lat])
  await page.mouse.click(pt.x, pt.y)
}

async function stepsOneToThree(page: Page, shots: boolean) {
  // 1. baseline: 6 vehicles, 2–3 breaches
  expect(await storeState<number>(page, '(s) => s.state.evaluated.kpis.vehicles_used')).toBe(6)
  const breaches = await kpi(page, 'kpi-breaches')
  expect(breaches).toBeGreaterThanOrEqual(2)
  expect(breaches).toBeLessThanOrEqual(3)
  if (shots) await page.screenshot({ path: `${M3}/01-baseline.png` })
  const baseCost = await kpi(page, 'kpi-cost')
  const baseCo2 = await kpi(page, 'kpi-co2')

  // 2. drag an inner-city stop onto a truck (in the Gantt): violation in tree, Gantt and map at once; undo
  const owner = await vehicleOf(page, 'C01')
  const block = page.locator(`[data-testid="lane-${owner}"] [data-testid="gantt-block"][data-job="C01"]`)
  const bb = await block.boundingBox()
  const lane = await page.getByTestId('lane-T1').boundingBox()
  if (!bb || !lane) throw new Error('no Gantt boxes')
  await page.mouse.move(bb.x + bb.width / 2, bb.y + bb.height / 2)
  await page.mouse.down()
  await page.mouse.move(bb.x + bb.width / 2 + 8, bb.y + bb.height / 2 + 8, { steps: 3 })
  await page.mouse.move(bb.x + bb.width / 2 + 40, lane.y + lane.height / 2, { steps: 12 })
  await page.mouse.up()
  await expect.poll(() => vehicleOf(page, 'C01')).toBe('T1')
  await expect(page.locator('[data-testid="stop-row"][data-job="C01"] [data-testid="violation-pill"]', { hasText: /Inner-city|Innenstadt/ })).toHaveCount(1)
  await expect(page.locator('[data-testid="gantt-block"][data-job="C01"] rect[stroke="#EF4444"]').first()).toBeVisible()
  expect(await kpi(page, 'kpi-breaches')).toBeGreaterThan(breaches)
  if (shots) await page.screenshot({ path: `${M3}/02-violation.png` })
  await page.getByTestId('undo').click()
  await expect.poll(() => kpi(page, 'kpi-breaches')).toBe(breaches)

  // 3. optimize 10 s with live routes: fewer vehicles, no breaches, lower cost and CO₂
  await page.getByTestId('time-limit').selectOption('10000')
  const done = await storeState<number>(page, '(s) => s.runsDone')
  await page.getByTestId('optimize').click()
  await page.waitForFunction(() => (window as unknown as { __vienna: { store: { getState: () => { preview: unknown } } } }).__vienna.store.getState().preview !== null, null, { timeout: 30_000 })
  await expect(page.getByTestId('sparkline')).toBeVisible()
  await page.waitForTimeout(2500)
  if (shots) await page.screenshot({ path: `${M3}/03-live-optimize.png` })
  await page.waitForFunction((n) => (window as unknown as { __vienna: { store: { getState: () => { runsDone: number } } } }).__vienna.store.getState().runsDone > n, done, { timeout: 60_000 })
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  expect(await storeState<number>(page, '(s) => s.state.evaluated.kpis.vehicles_used')).toBeLessThan(6)
  expect(await kpi(page, 'kpi-cost')).toBeLessThan(baseCost)
  expect(await kpi(page, 'kpi-co2')).toBeLessThan(baseCo2)
}

test('storyline §1.1 steps 1–10 at 1920×1080', async ({ page }) => {
  test.setTimeout(300_000)
  const { errors, foreign } = await open(page)
  await stepsOneToThree(page, true)

  // 4. tick two tours → Optimize selected; then Re-sequence
  const used = await storeState<string[]>(page, '(s) => s.state.plan.routes.filter((r) => r.items.length).map((r) => r.vehicle_id)')
  for (const v of used.slice(0, 2)) await page.getByTestId(`tick-${v}`).check()
  await page.getByTestId('time-limit').selectOption('2000')
  await runVia(page, 'optimize-selected')
  await runVia(page, 'resequence')
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  await page.screenshot({ path: `${M3}/04-selected-resequenced.png` })

  // 5. play: trucks move; scrub to 09:15 by clicking the time axis
  const c0 = await page.evaluate(() => (window as unknown as { __vienna: { clock: { getState: () => { clock: number } } } }).__vienna.clock.getState().clock)
  await page.getByTestId('speed').selectOption('300')
  await page.getByTestId('play').click()
  await page.waitForTimeout(1500)
  await page.getByTestId('play').click()
  const c1 = await page.evaluate(() => (window as unknown as { __vienna: { clock: { getState: () => { clock: number } } } }).__vienna.clock.getState().clock)
  expect(c1).toBeGreaterThan(c0 + 200)
  const axis = await page.getByTestId('gantt-axis').boundingBox()
  if (!axis) throw new Error('no axis')
  await page.mouse.click(axis.x + ((33300 - 19800) / 36000) * axis.width, axis.y + axis.height / 2)
  await expect(page.getByTestId('clock-readout')).toHaveText(/^09:1[45]/)
  await page.evaluate(() => (window as unknown as { __vienna: { clockApi: { set: (c: number) => void } } }).__vienna.clockApi.set(33300))
  const trucks = await page.evaluate(() => (window as unknown as { __vienna: { map: { getSource: (s: string) => { serialize: () => { data: { features: unknown[] } } } } } }).__vienna.map.getSource('trucks').serialize().data.features.length)
  expect(trucks).toBeGreaterThan(0)
  await idle(page)
  await page.screenshot({ path: `${M3}/05-playback-0915.png` })

  // 6. Freeze here with a breakdown of a truck on the road
  await page.getByTestId('freeze-menu').click()
  const pick = page.locator('[data-testid^="breakdown-T"]').first()
  const hasTruck = (await pick.count()) > 0
  await (hasTruck ? pick : page.locator('[data-testid^="breakdown-"]').first()).click()
  await expect(page.getByTestId('frozen-overlay')).toBeVisible()
  expect(await storeState<number>(page, '(s) => s.state.plan.unassigned.length')).toBeGreaterThan(0)
  await expect(page.getByTestId('lock-icon').first()).toBeVisible()
  await page.screenshot({ path: `${M3}/06-freeze-breakdown.png` })

  // 7. rush order by map click → pickup in Unassigned
  await page.getByTestId('rush-toggle').click()
  await clickMap(page, 16.3585, 48.2033)
  await page.getByTestId('preset-cafe_empties').click()
  await expect(page.locator('[data-testid="stop-row"][data-job="R01"]')).toBeVisible()
  // the clock stays at the freeze time after an injection
  await expect(page.getByTestId('clock-readout')).toHaveText(/^09:1[45]/)
  await page.screenshot({ path: `${M3}/07-rush-order.png` })

  // 8. optimize: everything assigned again, constraints hold, fresh goods go out from a depot
  await page.getByTestId('time-limit').selectOption('5000')
  await runVia(page, 'optimize')
  expect(await storeState<number>(page, '(s) => s.state.plan.unassigned.length')).toBe(0)
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  const freshOk = await storeState<boolean>(page, `(s) => {
    const p = s.session.problem, sh = s.state.shift
    return s.state.plan.routes.every((r) => {
      const n = (sh.locked[r.vehicle_id] ?? []).length
      if (!n || r.items[n - 1].type === 'reload') return true
      let reload = false
      return r.items.slice(n).every((it) => {
        if (it.type === 'reload') { reload = true; return true }
        if (it.type !== 'stop') return true
        const j = p.jobs.find((x) => x.id === it.job_id)
        const fresh = j.delivery.crates + j.delivery.pallets + j.delivery.weight_kg > 0 && !sh.onboard[it.job_id]
        return !fresh || reload
      })
    })
  }`)
  expect(freshOk).toBe(true)
  await page.screenshot({ path: `${M3}/08-replanned.png` })

  // 9. switch scenarios: Innere Stadt, then Mid-shift disruption (opens frozen)
  await page.getByTestId('scenario-select').selectOption('innere-stadt-crunch')
  await expect.poll(() => storeState<string>(page, '(s) => s.session?.scenario.id')).toBe('innere-stadt-crunch')
  await idle(page)
  await page.getByTestId('scenario-select').selectOption('mid-shift-disruption')
  await expect.poll(() => storeState<string>(page, '(s) => s.session?.scenario.id')).toBe('mid-shift-disruption')
  await expect(page.getByTestId('frozen-overlay')).toBeVisible()
  await idle(page)
  await page.screenshot({ path: `${M3}/09-scenario-mid-shift.png` })

  // 10. German/English, district overlay, 3D
  await page.getByTestId('lang-de').click()
  await expect(page.getByTestId('optimize')).toHaveText('Optimieren')
  await page.getByTestId('toggle-districts').click()
  await page.getByTestId('toggle-districts').click()
  await page.getByTestId('toggle-threeD').click()
  await expect.poll(() => page.evaluate(() => (window as unknown as { __vienna: { map: { getPitch: () => number } } }).__vienna.map.getPitch())).toBeGreaterThan(0)
  await idle(page)
  await page.screenshot({ path: `${M3}/10-german-3d.png` })
  await page.getByTestId('toggle-threeD').click()
  await page.getByTestId('lang-en').click()
  await expect(page.getByTestId('optimize')).toHaveText('Optimize')
  expect(errors).toEqual([])
  expect(foreign).toEqual([])
})

test('storyline steps 1–3 at 1440×900', async ({ page }) => {
  test.setTimeout(180_000)
  await page.setViewportSize({ width: 1440, height: 900 })
  const { errors } = await open(page)
  await stepsOneToThree(page, false)
  await page.screenshot({ path: `${M3}/11-optimized-1440.png` })
  expect(errors).toEqual([])
})
