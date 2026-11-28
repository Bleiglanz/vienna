// Smoke test against a running server (S5.11): node scripts/smoke.mjs [base-url]
const base = process.argv[2] || process.env.SMOKE_URL || 'http://127.0.0.1:8080'
const fail = (m) => { console.error('SMOKE FAIL:', m); process.exit(1) }
async function j(method, path, body) {
  const r = await fetch(base + path, { method, headers: body ? { 'content-type': 'application/json' } : {}, body: body ? JSON.stringify(body) : undefined })
  const t = await r.text()
  let v = null
  try { v = JSON.parse(t) } catch { /* not json */ }
  return { status: r.status, v }
}
const t0 = Date.now()
const h = await j('GET', '/api/v1/health')
if (h.status !== 200 || h.v.status !== 'ok') fail('health ' + h.status)
console.log('health:', h.v.graph_version, h.v.store, h.v.solvers.map((s) => s.name).join(','))
const s = await j('POST', '/api/v1/sessions', { scenario_id: 'vienna-morning-wave' })
if (s.status !== 200) fail('create session ' + s.status)
const id = s.v.session_id
let seq = s.v.state.seq
console.log('session', id, 'baseline breaches', s.v.state.evaluated.kpis.violation_count)
const e = await j('POST', `/api/v1/sessions/${id}/edit`, { base_seq: seq, op: { op: 'move_item', from: { vehicle_id: 'T1', index: 0 }, to_vehicle_id: 'T2', to_index: 0, to_new_trip: false } })
if (e.status !== 200) fail('edit ' + e.status + ' ' + JSON.stringify(e.v))
const u = await j('POST', `/api/v1/sessions/${id}/undo`, { base_seq: e.v.seq })
if (u.status !== 200 || u.v.seq !== seq) fail('undo')
seq = u.v.seq
const run = await j('POST', `/api/v1/sessions/${id}/solve`, { base_seq: seq, mode: { type: 'global' }, time_limit_ms: 2000 })
if (run.status !== 202) fail('solve ' + run.status + ' ' + JSON.stringify(run.v))
const res = await fetch(`${base}/api/v1/sessions/${id}/runs/${run.v.run_id}/events`)
const reader = res.body.getReader()
const dec = new TextDecoder()
let buf = ''
let completed = null
const seen = {}
while (!completed) {
  const { value, done } = await reader.read()
  if (done) break
  buf += dec.decode(value, { stream: true })
  let i
  while ((i = buf.indexOf('\n\n')) >= 0) {
    const block = buf.slice(0, i)
    buf = buf.slice(i + 2)
    const ev = /^event: (.*)$/m.exec(block)?.[1]
    const data = block.split('\n').filter((l) => l.startsWith('data: ')).map((l) => l.slice(6)).join('')
    if (!ev) continue
    seen[ev] = (seen[ev] || 0) + 1
    if (ev === 'completed') completed = JSON.parse(data)
    if (ev === 'failed') fail('run failed ' + data)
  }
}
if (!completed) fail('no completed event')
const k = completed.state.evaluated.kpis
console.log('events', JSON.stringify(seen), 'applied', completed.applied, 'cost', k.total_cost.toFixed(2), 'vehicles', k.vehicles_used, 'breaches', k.violation_count)
if (k.violation_count !== 0) fail('violation_count ' + k.violation_count)
console.log(`SMOKE OK in ${Date.now() - t0} ms · session ${id}`)
