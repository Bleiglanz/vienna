import { expect, test } from '@playwright/test'
import { ART, kpi, open, storeState, waitIdleRun } from './helpers'

test('S8 optimize with live routes, regional, re-sequence', async ({ page }) => {
  const { errors } = await open(page)
  const baseCost = await kpi(page, 'kpi-cost')
  await page.getByTestId('time-limit').selectOption('5000')
  await page.getByTestId('optimize').click()
  await expect(page.getByTestId('run-status')).toBeVisible()
  await page.waitForFunction(() => (window as unknown as { __vienna: { store: { getState: () => { preview: unknown } } } }).__vienna.store.getState().preview !== null, null, { timeout: 20_000 })
  await page.waitForTimeout(1200)
  await page.screenshot({ path: `${ART}/s8-live.png` })
  await waitIdleRun(page)
  await expect(page.getByTestId('toast').first()).toBeVisible()
  expect(await kpi(page, 'kpi-breaches')).toBe(0)
  expect(await kpi(page, 'kpi-cost')).toBeLessThan(baseCost)
  await page.screenshot({ path: `${ART}/s8-optimized.png` })

  // regional on two ticked tours: the other four stay identical
  const before = await storeState<{ vehicle_id: string; items: unknown[] }[]>(page, '(s) => s.state.plan.routes')
  const used = before.filter((r) => r.items.length > 0).map((r) => r.vehicle_id)
  const pick = used.slice(0, 2)
  for (const v of pick) await page.getByTestId(`tick-${v}`).check()
  await page.getByTestId('time-limit').selectOption('2000')
  await page.getByTestId('optimize-selected').click()
  await waitIdleRun(page)
  const after = await storeState<{ vehicle_id: string; items: unknown[] }[]>(page, '(s) => s.state.plan.routes')
  for (const r of after) if (!pick.includes(r.vehicle_id)) expect(r).toEqual(before.find((b) => b.vehicle_id === r.vehicle_id))

  // re-sequence, then undo restores
  const seqBefore = await storeState<number>(page, '(s) => s.state.seq')
  await page.getByTestId('resequence').click()
  await waitIdleRun(page)
  const seqAfter = await storeState<number>(page, '(s) => s.state.seq')
  if (seqAfter !== seqBefore) {
    await page.getByTestId('undo').click()
    await expect.poll(() => storeState<number>(page, '(s) => s.state.seq')).toBe(seqBefore)
  }
  expect(errors).toEqual([])
})
