// Load sanity (S20.3): N sessions, each one 2 s global solve, against a running server.
// Retries on 429 `busy` (queue full). Prints total time and per-run waiting.
const base = process.argv[2] || 'http://127.0.0.1:8080'
const n = Number(process.argv[3] || 20)
const post = async (path, body) => fetch(base + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
async function one(i) {
  const s = await (await post('/api/v1/sessions', { scenario_id: 'vienna-morning-wave' })).json()
  let r
  for (let attempt = 0; ; attempt++) {
    const res = await post(`/api/v1/sessions/${s.session_id}/solve`, { base_seq: s.state.seq, mode: { type: 'global' }, time_limit_ms: 2000 })
    if (res.status === 202) { r = await res.json(); break }
    if (res.status !== 429 || attempt > 200) throw new Error(`solve ${res.status} ${await res.text()}`)
    await new Promise((ok) => setTimeout(ok, 250))
  }
  const ev = await fetch(`${base}/api/v1/sessions/${s.session_id}/runs/${r.run_id}/events`)
  const text = await ev.text()
  if (!text.includes('event: completed')) throw new Error(`run ${i} did not complete`)
  return text.includes('event: queued')
}
const t0 = performance.now()
const queued = await Promise.all(Array.from({ length: n }, (_, i) => one(i)))
console.log(JSON.stringify({ sessions: n, completed: queued.length, queued: queued.filter(Boolean).length, total_s: Number(((performance.now() - t0) / 1000).toFixed(1)) }))
