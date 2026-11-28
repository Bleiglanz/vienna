// Edit latency: 50 move edits (forth and back) through the HTTP API; prints p50/p95 in ms.
const base = process.argv[2] || 'http://127.0.0.1:8080'
const post = async (path, body) => {
  const r = await fetch(base + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
  if (!r.ok) throw new Error(`${path} ${r.status} ${await r.text()}`)
  return r.json()
}
const s = await post('/api/v1/sessions', { scenario_id: 'vienna-morning-wave' })
let seq = s.state.seq
const times = []
for (let i = 0; i < 50; i++) {
  const op = i % 2 === 0
    ? { op: 'move_item', from: { vehicle_id: 'T1', index: 0 }, to_vehicle_id: 'T2', to_index: 0, to_new_trip: false }
    : { op: 'move_item', from: { vehicle_id: 'T2', index: 0 }, to_vehicle_id: 'T1', to_index: 0, to_new_trip: false }
  const t = performance.now()
  const st = await post(`/api/v1/sessions/${s.session_id}/edit`, { base_seq: seq, op })
  times.push(performance.now() - t)
  seq = st.seq
}
times.sort((a, b) => a - b)
const q = (p) => times[Math.min(times.length - 1, Math.floor(p * times.length))].toFixed(1)
console.log(JSON.stringify({ edits: times.length, p50_ms: Number(q(0.5)), p95_ms: Number(q(0.95)), max_ms: Number(times[times.length - 1].toFixed(1)) }))
