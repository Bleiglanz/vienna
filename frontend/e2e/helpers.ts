import { expect, type Page } from '@playwright/test'

export const ART = '../artifacts'

/** Fresh session for `scenario`, map loaded and idle; collects console errors and foreign requests. */
export async function open(page: Page, scenario = 'vienna-morning-wave', opts: { lang?: 'en' | 'de' } = {}) {
  const errors: string[] = []
  const foreign: string[] = []
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text())
  })
  page.on('pageerror', (e) => errors.push(String(e)))
  page.on('request', (r) => {
    const u = new URL(r.url())
    if (!['127.0.0.1', 'localhost'].includes(u.hostname) && !u.protocol.startsWith('data') && !u.protocol.startsWith('blob')) foreign.push(r.url())
  })
  await page.addInitScript(
    ([sc, lang]) => {
      if (!sessionStorage.getItem('e2e-init')) {
        localStorage.clear()
        localStorage.setItem('vienna.scenario', sc as string)
        localStorage.setItem('vienna.lang', (lang as string) ?? 'en')
        sessionStorage.setItem('e2e-init', '1')
      }
    },
    [scenario, opts.lang ?? 'en'],
  )
  await page.goto('/?e2e=1')
  await page.waitForFunction(() => {
    const v = (window as unknown as { __vienna?: { map?: { loaded: () => boolean }; store?: { getState: () => { state: unknown } } } }).__vienna
    return !!v?.map?.loaded() && !!v.store?.getState().state
  }, null, { timeout: 60_000 })
  await idle(page)
  return { errors, foreign }
}

export async function idle(page: Page) {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        const map = (window as unknown as { __vienna: { map: { loaded: () => boolean; once: (e: string, f: () => void) => void; areTilesLoaded: () => boolean } } }).__vienna.map
        if (map.loaded() && map.areTilesLoaded()) setTimeout(resolve, 300)
        else map.once('idle', () => setTimeout(resolve, 300))
        setTimeout(resolve, 8000)
      }),
  )
}

export const kpi = async (page: Page, id: string) => Number(await page.getByTestId(id).locator('[data-value]').getAttribute('data-value'))

export async function storeState<T>(page: Page, f: string): Promise<T> {
  return page.evaluate((src) => {
    const s = (window as unknown as { __vienna: { store: { getState: () => unknown } } }).__vienna.store.getState()
    return new Function('s', `return (${src})(s)`)(s)
  }, f) as Promise<T>
}

/** Pointer drag with intermediate moves so @dnd-kit activates. */
export async function dragTo(page: Page, from: { x: number; y: number }, to: { x: number; y: number }) {
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(from.x + 6, from.y + 6, { steps: 3 })
  await page.mouse.move(to.x, to.y, { steps: 12 })
  await page.mouse.move(to.x, to.y + 1, { steps: 2 })
  await page.mouse.up()
}

export async function center(page: Page, sel: ReturnType<Page['locator']>) {
  const b = await sel.boundingBox()
  expect(b).not.toBeNull()
  return { x: (b?.x ?? 0) + (b?.width ?? 0) / 2, y: (b?.y ?? 0) + (b?.height ?? 0) / 2 }
}

export const runsDone = (page: Page) => storeState<number>(page, '(s) => s.runsDone')

/** Clicks `testId` and waits until that run has ended. */
export async function runVia(page: Page, testId: string) {
  const before = await runsDone(page)
  await page.getByTestId(testId).click()
  await page.waitForFunction((n) => (window as unknown as { __vienna: { store: { getState: () => { runsDone: number } } } }).__vienna.store.getState().runsDone > n, before, { timeout: 90_000 })
}

/** Waits until no run is active. */
export async function waitIdleRun(page: Page) {
  await page.waitForFunction(() => !(window as unknown as { __vienna: { store: { getState: () => { run: unknown } } } }).__vienna.store.getState().run, null, { timeout: 90_000 })
}
