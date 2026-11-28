import { expect, test } from '@playwright/test'
import { ART, open } from './helpers'

test('S20 About dialog, CSP on, no violations', async ({ page }) => {
  const csp: string[] = []
  page.on('console', (m) => {
    if (/Content Security Policy/i.test(m.text())) csp.push(m.text())
  })
  const { errors } = await open(page)
  const resp = await page.request.get('/')
  expect(resp.headers()['content-security-policy']).toContain("default-src 'self'")
  await page.getByTestId('about-button').click()
  const dialog = page.getByTestId('about-dialog')
  await expect(dialog).toBeVisible()
  await expect(dialog).toContainText('OpenStreetMap')
  await expect(dialog).toContainText('vrp-core')
  await expect(dialog).toContainText(/45-minute/)
  await page.screenshot({ path: `${ART}/s20-about.png` })
  await page.keyboard.press('Escape')
  await dialog.getByRole('button').first().click()
  await expect(dialog).toHaveCount(0)
  expect(csp).toEqual([])
  expect(errors).toEqual([])
})
