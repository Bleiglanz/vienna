// Fixed-height inspector: selected stop or vehicle (S7.5, S18.3).
import { displayed, useStore } from '../store/store'
import { eur, num, useT } from '../i18n'
import { hhmm, hmm } from '../lib/time'
import { violationText } from '../lib/model'

function KV({ k, v, testId }: { k: string; v: React.ReactNode; testId?: string }) {
  return (
    <div className="flex items-baseline justify-between gap-2">
      <span className="text-[10.5px]" style={{ color: 'var(--muted)' }}>{k}</span>
      <span className="num text-[11px]" data-testid={testId}>{v}</span>
    </div>
  )
}

export function Inspector() {
  const tr = useT()
  const s = useStore()
  const d = displayed(s)
  const p = s.session?.problem
  const sel = s.selected
  let body: React.ReactNode = <div className="text-[11px]" style={{ color: 'var(--muted)' }}>{tr('inspector_empty')}</div>
  if (d && p && sel?.kind === 'stop') {
    const job = p.jobs.find((j) => j.id === sel.jobId)
    let act = null
    let vid: string | null = null
    for (const r of d.evaluated.routes)
      for (const a of r.activities)
        if (a.kind.type === 'stop' && a.kind.job_id === sel.jobId) {
          act = a
          vid = r.vehicle_id
        }
    const pin = s.state?.shift.pinned[sel.jobId]
    const onboard = s.state?.shift.onboard[sel.jobId]
    if (job)
      body = (
        <>
          <div className="mb-1 flex items-center gap-2">
            <span className="text-[12.5px] font-semibold">{job.customer_name}</span>
            <span className="num text-[10.5px]" style={{ color: 'var(--muted)' }}>{job.id}{vid ? ` · ${vid}` : ''}</span>
          </div>
          <div className="grid grid-cols-3 gap-x-4 gap-y-0.5">
            <KV k={tr('window')} v={`${hhmm(job.time_window.start)}–${hhmm(job.time_window.end)}`} />
            <KV k={tr('arrival')} v={act ? hhmm(act.arrival) : '–'} />
            <KV k={tr('wait')} v={act ? `${Math.round(act.wait / 60)} ${tr('unit_min')}` : '–'} />
            <KV k={tr('service')} v={act ? `${hhmm(act.start)}–${hhmm(act.end)}` : '–'} />
            <KV k={tr('load_after')} v={act ? `${act.load_after.crates} ${tr('unit_crates')} · ${act.load_after.pallets} ${tr('unit_pallets')}` : '–'} />
            <KV k={tr('drive_since_break')} v={act ? hmm(act.drive_since_break_s) : '–'} />
            <KV k={tr('pin_state')} v={pin ? tr('pinned_to', { v: pin }) : tr('not_pinned')} testId="inspector-pin" />
            <KV k={tr('onboard_state')} v={onboard ? tr('on_board_of', { v: onboard }) : tr('at_depot')} />
          </div>
          <div className="mt-1 flex flex-wrap gap-1">
            <span className="text-[10.5px]" style={{ color: 'var(--muted)' }}>{tr('violations')}:</span>
            {act && act.violations.length > 0 ? act.violations.map((v, i) => <span key={i} className="pill pill-bad">{violationText(v)}</span>) : <span className="text-[10.5px]">{tr('none')}</span>}
          </div>
        </>
      )
  } else if (d && p && (sel?.kind === 'vehicle' || sel?.kind === 'item')) {
    const r = d.evaluated.routes.find((x) => x.vehicle_id === sel.vehicleId)
    const v = p.vehicles.find((x) => x.id === sel.vehicleId)
    if (r && v)
      body = (
        <>
          <div className="mb-1 flex items-center gap-2">
            <span className="text-[12.5px] font-semibold">{v.label}</span>
            <span className="text-[10.5px]" style={{ color: 'var(--muted)' }}>{tr('route_totals')}</span>
          </div>
          <div className="grid grid-cols-3 gap-x-4 gap-y-0.5">
            <KV k={tr('depart_back')} v={r.used ? `${hhmm(r.depart)}–${hhmm(r.back)}` : '–'} />
            <KV k={tr('distance')} v={`${num(r.distance_m / 1000, 1)} ${tr('unit_km')}`} />
            <KV k={tr('cost')} v={eur(r.cost, 2)} />
            <KV k={tr('driving_time')} v={hmm(r.driving_s)} />
            <KV k={tr('waiting')} v={hmm(r.waiting_s)} />
            <KV k={tr('co2')} v={`${num(r.co2_kg, 1)} ${tr('unit_kg')}`} />
            <KV k={tr('breaks')} v={hmm(r.break_s)} />
            <KV k={tr('reloads')} v={hmm(r.reload_s)} />
            <KV k={tr('trip')} v={r.trips} />
          </div>
        </>
      )
  }
  return (
    <div className="h-[132px] shrink-0 overflow-hidden border-t px-3 py-2" style={{ borderColor: 'var(--line)', background: 'var(--panel)' }} data-testid="inspector">
      {body}
    </div>
  )
}
