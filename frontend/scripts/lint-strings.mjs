// Fails when JSX text with letters appears in src/components outside t(...) (S19.4).
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'

const root = new URL('../src/components', import.meta.url).pathname
const files = []
const walk = (d) => { for (const f of readdirSync(d)) { const p = join(d, f); if (statSync(p).isDirectory()) walk(p); else if (p.endsWith('.tsx')) files.push(p) } }
try { walk(root) } catch { process.exit(0) }
// Allowed literal text: brand name, units and symbols that are not language-specific.
const allowed = new Set(['VIENNA DISPATCH', 'CO₂', 'DE', 'EN', 'km', 'kg', '€', 'h', 'min', 'cr', 'pl', 'T', 'V', 'Gen', 'OSM'])
let bad = 0
for (const f of files) {
  const src = readFileSync(f, 'utf8').replace(/\{\/\*[\s\S]*?\*\/\}/g, '')
  const re = />([^<>{}]*[A-Za-zÄÖÜäöüß][^<>{}]*)</g
  let m
  while ((m = re.exec(src))) {
    const text = m[1].trim()
    if (!text || allowed.has(text)) continue
    // skip TypeScript generics / arrow functions mis-detected as JSX text
    if (/=>|[;=()]|^\w+(\[\])?$/.test(text) && !/\s/.test(text.replace(/=>.*/, ''))) continue
    if (/[=;()]/.test(text)) continue
    const line = src.slice(0, m.index).split('\n').length
    console.error(`${f}:${line}: untranslated JSX text "${text}"`)
    bad++
  }
}
if (bad) { console.error(`${bad} untranslated string(s)`); process.exit(1) }
