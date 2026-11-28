// Prints the distinct text-font stacks used by the generated dark style (S3.5).
import { layers, namedFlavor } from '@protomaps/basemaps'
const out = new Set()
for (const lang of ['de', 'en']) {
  for (const l of layers('protomaps', namedFlavor('dark'), { lang })) {
    const f = l.layout && l.layout['text-font']
    if (Array.isArray(f) && f.every((x) => typeof x === 'string')) out.add(f.join(','))
  }
}
console.log(JSON.stringify([...out]))
