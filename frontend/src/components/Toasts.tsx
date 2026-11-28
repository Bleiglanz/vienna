import { useStore } from '../store/store'

const tones = {
  ok: { border: '#065f46', color: '#a7f3d0' },
  warn: { border: '#92400e', color: '#fde68a' },
  bad: { border: '#7f1d1d', color: '#fecaca' },
  info: { border: '#1e293b', color: '#e2e8f0' },
}

export function Toasts() {
  const toasts = useStore((s) => s.toasts)
  const drop = useStore((s) => s.dropToast)
  return (
    <div className="pointer-events-none fixed bottom-4 left-1/2 z-50 flex -translate-x-1/2 flex-col items-center gap-1.5" data-testid="toasts">
      {toasts.map((t) => (
        <div
          key={t.id}
          role="status"
          data-testid="toast"
          data-tone={t.tone}
          className="pointer-events-auto rounded border px-3 py-1.5 text-[12px] shadow-lg"
          style={{ background: '#0c121e', borderColor: tones[t.tone].border, color: tones[t.tone].color }}
          onClick={() => drop(t.id)}
        >
          {t.text}
        </div>
      ))}
    </div>
  )
}
