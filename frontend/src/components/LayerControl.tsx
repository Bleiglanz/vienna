// Map layer toggles: Districts, 3D, Names (S17.1).
import { useStore } from '../store/store'
import { useT } from '../i18n'

export function LayerControl() {
  const tr = useT()
  const ui = useStore((s) => s.ui)
  const setUi = useStore((s) => s.setUi)
  const toggle = (k: 'districts' | 'threeD' | 'names', label: string) => (
    <button key={k} aria-pressed={ui[k]} data-testid={`toggle-${k}`} onClick={() => setUi({ [k]: !ui[k] })}>{label}</button>
  )
  return (
    <div className="absolute right-2 top-2 z-10" aria-label={tr('map_layers')}>
      <div className="seg h-[24px] text-[11px]">
        {toggle('districts', tr('districts'))}
        {toggle('threeD', tr('view_3d'))}
        {toggle('names', tr('names'))}
      </div>
    </div>
  )
}
