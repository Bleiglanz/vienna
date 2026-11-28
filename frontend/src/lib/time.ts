// Times are seconds since local midnight; always shown as HH:MM.
export const hhmm = (s: number): string => {
  const v = Math.max(0, Math.round(s / 60))
  return `${String(Math.floor(v / 60) % 24).padStart(2, '0')}:${String(v % 60).padStart(2, '0')}`
}
export const hhmmss = (s: number): string => {
  const v = Math.max(0, Math.floor(s))
  const h = Math.floor(v / 3600) % 24
  const m = Math.floor((v % 3600) / 60)
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(v % 60).padStart(2, '0')}`
}
/** `2:48` for a duration in seconds. */
export const hmm = (s: number): string => {
  const m = Math.max(0, Math.round(s / 60))
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`
}
export const mins = (s: number): number => Math.round(s / 60)
