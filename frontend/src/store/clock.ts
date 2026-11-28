// Playback clock: NOT React state (Appendix E 18). Subscribers write to the DOM / map directly.
import { createStore } from 'zustand/vanilla'

export const SPEEDS = [1, 5, 20, 60, 300] as const

export interface ClockState {
  clock: number
  playing: boolean
  speed: number
  /** End of the playable domain (latest shift end). */
  end: number
}

export const clockStore = createStore<ClockState>(() => ({ clock: 5.5 * 3600, playing: false, speed: 60, end: 15.5 * 3600 }))

let raf = 0
let last = 0
function frame(now: number) {
  const s = clockStore.getState()
  if (!s.playing) {
    raf = 0
    return
  }
  const dt = Math.max(0, (now - last) / 1000)
  last = now
  const next = s.clock + dt * s.speed
  if (next >= s.end) clockStore.setState({ clock: s.end, playing: false })
  else clockStore.setState({ clock: next })
  raf = requestAnimationFrame(frame)
}

export const clock = {
  set: (c: number) => clockStore.setState({ clock: Math.min(Math.max(c, 0), clockStore.getState().end) }),
  play: () => {
    if (clockStore.getState().playing) return
    clockStore.setState({ playing: true })
    last = performance.now()
    if (!raf) raf = requestAnimationFrame(frame)
  },
  pause: () => {
    const s = clockStore.getState()
    if (!s.playing) return
    // account for the time since the last frame (frames may be sparse under load)
    const c = Math.min(s.end, s.clock + (Math.max(0, performance.now() - last) / 1000) * s.speed)
    clockStore.setState({ playing: false, clock: c })
  },
  toggle: () => (clockStore.getState().playing ? clock.pause() : clock.play()),
  speed: (speed: number) => clockStore.setState({ speed }),
  setEnd: (end: number) => clockStore.setState({ end }),
}
