import { expect, test } from '@playwright/test'
import { ART, center, dragTo, open, storeState } from './helpers'

test('S12 freeze with breakdown, locked rows, illegal drop refused, undo unfreezes', async ({ page }) => {
  const { errors } = await open(page)
  await page.evaluate(() => (window as unknown as { __vienna: { clockApi: { set: (c: number) => void } } }).__vienna.clockApi.set(33300))
  await page.getByTestId('freeze-menu').click()
  const truck = page.locator('[data-testid^="breakdown-T"]').first()
  await expect(truck).toBeVisible()
  const broken = ((await truck.getAttribute('data-testid')) ?? '').replace('breakdown-', '')
  const poolBefore = Number(await page.getByTestId('pool-count').textContent())
  await truck.click()
  await expect(page.getByTestId('frozen-overlay')).toBeVisible()
  await expect(page.getByTestId(`out-of-service-${broken}`)).toBeVisible()
  await expect(page.getByTestId('lock-icon').first()).toBeVisible()
  await expect.poll(async () => Number(await page.getByTestId('pool-count').textContent())).toBeGreaterThan(poolBefore)
  await page.screenshot({ path: `${ART}/s12-frozen.png` })

  // a fresh delivery from the broken truck into another on-road vehicle's current trip → K4 toast
  const target = await storeState<string | null>(
    page,
    `(s) => { const sh = s.state.shift; return s.state.plan.routes.map((r) => r.vehicle_id).find((v) => v !== '${broken}' && !sh.disabled[v] && (sh.locked[v] ?? []).length > 0 && sh.locked[v][sh.locked[v].length - 1].type !== 'reload' && s.state.plan.routes.find((r) => r.vehicle_id === v).items.length > sh.locked[v].length) ?? null }`,
  )
  expect(target).not.toBeNull()
  for (const v of ['T1', 'T2', 'T3', 'V1', 'V2', 'V3']) if (v !== target) await page.getByTestId(`collapse-${v}`).click()
  const freshRow = page.getByTestId('pool').getByTestId('stop-row').first()
  const unlocked = page.getByTestId(`card-${target}`).locator('[data-testid="stop-row"]:not(:has([data-testid="lock-icon"]))').first()
  await unlocked.scrollIntoViewIfNeeded()
  await freshRow.scrollIntoViewIfNeeded()
  await dragTo(page, await center(page, freshRow), await center(page, unlocked))
  await expect(page.getByTestId('toast').filter({ hasText: /without these goods/ })).toBeVisible()

  // undo removes the freeze
  await page.getByTestId('undo').click()
  await expect(page.getByTestId('frozen-overlay')).toHaveCount(0)
  expect(await storeState<number | null>(page, '(s) => s.state.shift.frozen_at')).toBeNull()
  // the refused edit is an expected 422 that Chromium logs as a failed resource
  expect(errors.filter((e) => !/status of 4\d\d/.test(e))).toEqual([])
})
