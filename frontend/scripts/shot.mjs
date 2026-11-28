// node scripts/shot.mjs out.png [width] [height] [lang] — screenshot of the running app.
import { chromium } from '@playwright/test'
const [out, w = '1920', h = '1080', lang = 'en'] = process.argv.slice(2)
const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] })
const p = await b.newPage({ viewport: { width: Number(w), height: Number(h) } })
p.on('console', (m) => { if (m.type() === 'error') console.log('console error', m.text().slice(0, 300)) })
await p.addInitScript((l) => localStorage.setItem('vienna.lang', l), lang)
await p.goto('http://127.0.0.1:8080/?e2e=1')
await p.waitForFunction(() => window.__vienna?.map?.loaded() && window.__vienna?.store?.getState().state, null, { timeout: 30000 })
await p.waitForTimeout(2500)
await p.screenshot({ path: out })
await b.close()
