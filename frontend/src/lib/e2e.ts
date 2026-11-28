// Test hooks, active only with `?e2e=1`.
export const E2E = typeof location !== 'undefined' && new URLSearchParams(location.search).has('e2e')

/** Counts renders of the main panes (S11: no React render per frame). */
export function countRender(name: string) {
  if (!E2E) return
  const w = window as unknown as { __vienna?: { renders?: Record<string, number> } }
  w.__vienna ??= {}
  const r = (w.__vienna.renders ??= {})
  r[name] = (r[name] ?? 0) + 1
}
