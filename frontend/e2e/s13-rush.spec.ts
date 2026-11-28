import { expect, test } from '@playwright/test'
import { ART, center, dragTo, open, storeState } from './helpers'

test('S13 rush order by map click, then onto a van', async ({ page }) => {
  const { errors } = await open(page)
  await page.getByTestId('rush-toggle').click()
  // a street point in Neubau
  const pt = await page.evaluate(() => {
    const map = (window as unknown as { __vienna: { map: { project: (p: [number, number]) => { x: number; y: number }; getContainer: () => HTMLElement } } }).__vienna.map
    const p = map.project([16.3585, 48.2033])
    const r = map.getContainer().getBoundingClientRect()
    return { x: r.left + p.x, y: r.top + p.y }
  })
  await page.mouse.click(pt.x, pt.y)
  await expect(page.getByTestId('rush-popover')).toBeVisible()
  await page.screenshot({ path: `${ART}/s13-popover.png` })
  await page.getByTestId('preset-cafe_empties').click()
  const row = page.locator('[data-testid="stop-row"][data-job="R01"]')
  await expect(row).toBeVisible()
  await expect(row.getByTestId('rush-tag')).toBeVisible()
  expect(await storeState<string[]>(page, '(s) => s.state.plan.unassigned')).toContain('R01')
  // drag it onto a van
  for (const v of ['T1', 'T2', 'T3', 'V2', 'V3']) await page.getByTestId(`collapse-${v}`).click()
  const vanRow = page.getByTestId('card-V1').getByTestId('stop-row').last()
  await vanRow.scrollIntoViewIfNeeded()
  await row.scrollIntoViewIfNeeded()
  await dragTo(page, await center(page, row), await center(page, vanRow))
  await expect.poll(() => storeState<string | null>(page, `(s) => s.state.plan.routes.find((r) => r.items.some((i) => i.job_id === 'R01'))?.vehicle_id ?? null`)).toBe('V1')
  await page.screenshot({ path: `${ART}/s13-rush.png` })
  expect(errors).toEqual([])
})
