import { expect, test } from '@playwright/test'
import { ART, open, runVia, storeState } from './helpers'

const vehicleOf = (page: import('@playwright/test').Page, job: string) =>
  storeState<string | null>(page, `(s) => s.state.plan.routes.find((r) => r.items.some((i) => i.job_id === '${job}'))?.vehicle_id ?? null`)

test('S18 pins survive Optimize and Optimize selected; unpin', async ({ page }) => {
  const { errors } = await open(page)
  const row = page.getByTestId('card-V2').getByTestId('stop-row').first()
  const job = (await row.getAttribute('data-job')) ?? ''
  await row.hover()
  await row.getByTestId('pin-toggle').click()
  await expect(row.getByTestId('pin-toggle')).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator(`[data-testid="gantt-block"][data-job="${job}"] [data-testid="gantt-pin"]`)).toHaveCount(1)
  const onMap = await page.evaluate((j) => {
    const src = (window as unknown as { __vienna: { map: { getSource: (s: string) => { serialize: () => { data: { features: { properties: { job_id: string; pinned: boolean } }[] } } } } } }).__vienna.map.getSource('stops')
    return src.serialize().data.features.find((f) => f.properties.job_id === j)?.properties.pinned
  }, job)
  expect(onMap).toBe(true)
  // inspector shows the pin
  await row.click()
  await expect(page.getByTestId('inspector-pin')).toContainText('V2')

  await page.getByTestId('time-limit').selectOption('5000')
  await runVia(page, 'optimize')
  expect(await vehicleOf(page, job)).toBe('V2')

  // Optimize selected on two other tours leaves V2 untouched
  const v2 = await storeState<unknown>(page, `(s) => s.state.plan.routes.find((r) => r.vehicle_id === 'V2')`)
  const others = (await storeState<string[]>(page, `(s) => s.state.plan.routes.filter((r) => r.vehicle_id !== 'V2' && r.items.length).map((r) => r.vehicle_id)`)).slice(0, 2)
  for (const v of others) await page.getByTestId(`tick-${v}`).check()
  await page.getByTestId('time-limit').selectOption('2000')
  await runVia(page, 'optimize-selected')
  expect(await storeState<unknown>(page, `(s) => s.state.plan.routes.find((r) => r.vehicle_id === 'V2')`)).toEqual(v2)
  expect(await vehicleOf(page, job)).toBe('V2')
  await page.screenshot({ path: `${ART}/s18-pins.png` })

  // unpin
  const pinned = page.locator(`[data-testid="stop-row"][data-job="${job}"]`)
  await pinned.scrollIntoViewIfNeeded()
  await pinned.hover()
  await pinned.getByTestId('pin-toggle').click()
  await expect.poll(() => storeState<number>(page, '(s) => Object.keys(s.state.shift.pinned).length')).toBe(0)
  expect(errors).toEqual([])
})
