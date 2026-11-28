import { expect, test } from '@playwright/test'
import { ART, open, storeState } from './helpers'

type Scale = { getState: () => { v0: number; v1: number } }
const scale = (page: import('@playwright/test').Page) =>
  page.evaluate(() => {
    const s = (window as unknown as { __vienna: { scale: Scale } }).__vienna.scale.getState()
    return { v0: s.v0, v1: s.v1 }
  })

test('S16 Gantt: drag a block between lanes, zoom, pan, reset', async ({ page }) => {
  const { errors } = await open(page)
  const block = page.getByTestId('lane-T1').getByTestId('gantt-block').nth(1)
  const job = await block.getAttribute('data-job')
  const b = await block.boundingBox()
  const lane = await page.getByTestId('lane-T2').boundingBox()
  const axis = await page.getByTestId('gantt-axis').boundingBox()
  expect(b && lane && axis).toBeTruthy()
  if (!b || !lane || !axis) return
  const { v0, v1 } = await scale(page)
  const x10 = axis.x + ((36000 - v0) / (v1 - v0)) * axis.width
  // the lane group's box spans from its first to last element; aim at its vertical middle
  const y2 = lane.y + lane.height / 2
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2)
  await page.mouse.down()
  await page.mouse.move(b.x + b.width / 2 + 8, b.y + b.height / 2 + 8, { steps: 3 })
  await page.mouse.move(x10, y2, { steps: 15 })
  await expect(page.getByTestId('drag-marker')).toHaveCount(1) // a vertical line has a zero-width box
  await page.mouse.up()
  await expect.poll(() => storeState<string | null>(page, `(s) => s.state.plan.routes.find((r) => r.items.some((i) => i.job_id === '${job}'))?.vehicle_id ?? null`)).toBe('T2')
  await expect(page.getByTestId('card-T2').locator(`[data-testid="stop-row"][data-job="${job}"]`)).toHaveCount(1)

  // zoom in: a 30-minute grid cell gets wider
  const cell = async () => {
    const xs = await page.getByTestId('gridline').evaluateAll((ls) => ls.map((l) => Number(l.getAttribute('x1'))))
    const st = await scale(page)
    const span = st.v1 - st.v0
    return ((xs[1] ?? 0) - (xs[0] ?? 0)) * (1800 / (span > 6 * 3600 ? 1800 : span > 2 * 3600 ? 900 : 300))
  }
  const before = await cell()
  await page.mouse.move(axis.x + axis.width / 2, lane.y + lane.height / 2)
  for (let i = 0; i < 4; i++) await page.mouse.wheel(0, -200)
  await expect.poll(cell).toBeGreaterThan(before * 1.3)
  // pan by dragging the axis
  const s1 = await scale(page)
  await page.mouse.move(axis.x + axis.width / 2, axis.y + axis.height / 2)
  await page.mouse.down()
  await page.mouse.move(axis.x + axis.width / 2 - 200, axis.y + axis.height / 2, { steps: 8 })
  await page.mouse.up()
  const s2 = await scale(page)
  expect(s2.v0).toBeGreaterThan(s1.v0)
  await page.screenshot({ path: `${ART}/s16-gantt.png` })
  // reset
  await page.getByTestId('zoom-reset').click()
  const s3 = await scale(page)
  expect(s3.v1 - s3.v0).toBe(10 * 3600)
  expect(errors).toEqual([])
})
