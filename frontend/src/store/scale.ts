// Shared Gantt x-scale: full domain [t0, t1] and the zoomed view [v0, v1] (S7.4, S11, S16).
import { create } from 'zustand'

export interface ScaleState {
  t0: number
  t1: number
  v0: number
  v1: number
  setDomain: (t0: number, t1: number) => void
  setView: (v0: number, v1: number) => void
  reset: () => void
  zoomAt: (t: number, factor: number) => void
  pan: (dt: number) => void
}

const MIN_SPAN = 30 * 60

export const useScale = create<ScaleState>((set, get) => ({
  t0: 5.5 * 3600,
  t1: 15.5 * 3600,
  v0: 5.5 * 3600,
  v1: 15.5 * 3600,
  setDomain: (t0, t1) => set({ t0, t1, v0: t0, v1: t1 }),
  setView: (v0, v1) => {
    const { t0, t1 } = get()
    let span = Math.min(Math.max(v1 - v0, MIN_SPAN), t1 - t0)
    let a = Math.max(t0, Math.min(v0, t1 - span))
    if (a + span > t1) a = t1 - span
    span = Math.max(span, 1)
    set({ v0: a, v1: a + span })
  },
  reset: () => set((s) => ({ v0: s.t0, v1: s.t1 })),
  zoomAt: (t, factor) => {
    const { v0, v1 } = get()
    const span = (v1 - v0) * factor
    const r = (t - v0) / (v1 - v0)
    get().setView(t - r * span, t - r * span + span)
  },
  pan: (dt) => {
    const { v0, v1 } = get()
    get().setView(v0 + dt, v1 + dt)
  },
}))

export const toX = (t: number, v0: number, v1: number, w: number) => ((t - v0) / (v1 - v0)) * w
export const toT = (x: number, v0: number, v1: number, w: number) => v0 + (x / w) * (v1 - v0)
