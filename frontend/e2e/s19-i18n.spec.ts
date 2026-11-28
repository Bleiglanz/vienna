import { expect, test } from '@playwright/test'
import { ART, open } from './helpers'

test('S19 German and English', async ({ page }) => {
  const { errors } = await open(page, 'vienna-morning-wave', { lang: 'en' })
  await expect(page.getByTestId('optimize')).toHaveText('Optimize')
  await page.getByTestId('lang-de').click()
  await expect(page.getByTestId('optimize')).toHaveText('Optimieren')
  await expect(page.getByTestId('kpi-cost')).toContainText('Kosten')
  await expect(page.getByTestId('kpi-distance')).toContainText(/\d,\d/)
  expect(await page.evaluate(() => document.documentElement.lang)).toBe('de')
  await page.screenshot({ path: `${ART}/s19-de.png` })
  await page.getByTestId('lang-en').click()
  await expect(page.getByTestId('optimize')).toHaveText('Optimize')
  await expect(page.getByTestId('kpi-distance')).toContainText(/\d\.\d/)
  await page.screenshot({ path: `${ART}/s19-en.png` })
  expect(errors).toEqual([])
})

test('S19 no ribbon overflow in German at 1440×900', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await open(page, 'vienna-morning-wave', { lang: 'de' })
  await expect(page.getByTestId('optimize')).toHaveText('Optimieren')
  const overflow = await page.getByTestId('ribbon').evaluate((ribbon) => {
    const box = ribbon.getBoundingClientRect()
    const bad: string[] = []
    for (const el of Array.from(ribbon.querySelectorAll('button, select, [data-testid^="kpi-"], span'))) {
      const r = el.getBoundingClientRect()
      if (r.width === 0) continue
      if (r.left < box.left - 0.5 || r.right > box.right + 0.5 || r.top < box.top - 0.5 || r.bottom > box.bottom + 0.5)
        bad.push(`${el.tagName} ${el.getAttribute('data-testid') ?? el.textContent?.slice(0, 20)}`)
      // buttons must show their full label
      if (el.tagName === 'BUTTON' && (el as HTMLElement).scrollWidth > (el as HTMLElement).clientWidth + 1)
        bad.push(`clipped ${el.getAttribute('data-testid') ?? el.textContent}`)
    }
    return bad
  })
  expect(overflow).toEqual([])
  await page.screenshot({ path: `${ART}/s19-de-1440.png` })
})
