// Rush-order presets at a clicked map point (S13.3).
import { useStore } from '../store/store'
import { clockStore } from '../store/clock'
import { useT, type Key } from '../i18n'

const PRESETS: { id: string; icon: string; key: Key; qty: string; skill?: Key }[] = [
  { id: 'cafe_empties', icon: '☕', key: 'preset_cafe_empties', qty: '36 kg · 12 cr' },
  { id: 'keg_return', icon: '🛢', key: 'preset_keg_return', qty: '300 kg · 20 cr' },
  { id: 'pallet_return', icon: '▦', key: 'preset_pallet_return', qty: '75 kg · 3 pl', skill: 'skill_tail_lift' },
]

export function RushPopover({ at, onClose }: { at: { lng: number; lat: number; x: number; y: number }; onClose: () => void }) {
  const tr = useT()
  const s = useStore()
  const pick = async (preset: string) => {
    const c = clockStore.getState().clock
    const frozen = s.state?.shift.frozen_at
    const ok = await s.inject(preset, at.lat, at.lng, Math.max(c, frozen ?? c))
    onClose()
    if (ok) s.setUi({ rushMode: false })
  }
  return (
    <div className="absolute z-30 w-[250px] rounded border p-2 shadow-xl" style={{ left: Math.max(8, at.x - 125), top: at.y + 12, background: 'var(--elev)', borderColor: 'var(--rush)' }} data-testid="rush-popover">
      <div className="mb-1.5 text-[11.5px] font-semibold" style={{ color: 'var(--rush)' }}>{tr('rush_title')}</div>
      {PRESETS.map((p) => (
        <button key={p.id} className="mb-1 flex w-full items-center gap-2 rounded px-2 py-1.5 text-left hover:bg-[#1b2740]" onClick={() => void pick(p.id)} data-testid={`preset-${p.id}`}>
          <span className="w-4 text-center">{p.icon}</span>
          <span className="flex-1">
            <span className="block text-[12px]">{tr(p.key)}</span>
            <span className="num block text-[10.5px]" style={{ color: 'var(--muted)' }}>{p.qty}{p.skill ? ` · ${tr(p.skill)}` : ''}</span>
          </span>
        </button>
      ))}
      <button className="btn mt-1 h-[24px] w-full justify-center" onClick={onClose}>{tr('cancel')}</button>
    </div>
  )
}
