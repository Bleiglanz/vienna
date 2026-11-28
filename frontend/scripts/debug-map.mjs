import { chromium } from '@playwright/test'
const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] })
const p = await b.newPage({ viewport: { width: 1920, height: 1080 } })
const reqs = {}
p.on('response', (r) => { const u = new URL(r.url()); const k = u.pathname.split('/').slice(0, 3).join('/') + ' ' + r.status(); reqs[k] = (reqs[k] || 0) + 1 })
p.on('console', (m) => console.log('console', m.type(), m.text().slice(0, 200)))
await p.goto('http://127.0.0.1:8080/?e2e=1')
await p.waitForTimeout(6000)
const info = await p.evaluate(() => {
  const m = window.__vienna.map
  const c = m.getCanvas()
  return { cw: c.width, ch: c.height, css: [c.style.width, c.style.height], container: [m.getContainer().clientWidth, m.getContainer().clientHeight], zoom: m.getZoom(), center: m.getCenter(), layers: m.getStyle().layers.length, routes: m.getSource('routes')?.serialize().data.features?.length, rendered: m.queryRenderedFeatures().length, gl: !!m.painter?.context?.gl }
})
console.log(JSON.stringify(info), JSON.stringify(reqs))
await b.close()
