// Lookups over the session's problem and the displayed plan.
import type { Activity, EvaluatedRoute, Job, ProblemView, Vehicle, Violation } from '../types/generated'
import { t } from '../i18n'
import { mins } from './time'

export function jobsById(p: ProblemView): Map<string, Job> {
  return new Map(p.jobs.map((j) => [j.id, j]))
}
export function vehiclesById(p: ProblemView): Map<string, Vehicle> {
  return new Map(p.vehicles.map((v) => [v.id, v]))
}

export const skillLabel = (s: string): string =>
  s === 'tail_lift' ? t('skill_tail_lift') : s === 'chilled_2_6c' ? t('skill_chilled') : s === 'inner_city_permit' ? t('skill_inner_city') : s

export const postalCode = (district: number): string => (district > 0 ? String(1000 + district * 10) : '–')

/** Short pill text for a violation (Appendix F). */
export function violationText(v: Violation): string {
  switch (v.type) {
    case 'late_arrival':
      return t('late', { m: Math.max(1, mins(v.late_by_s)) })
    case 'capacity_exceeded': {
      const unit = v.dimension === 'weight_kg' ? t('unit_kg') : v.dimension === 'crates' ? t('unit_crates') : t('unit_pallets')
      return t('over_capacity', { n: v.excess, unit })
    }
    case 'missing_skill':
      return t('no_skill', { skill: skillLabel(v.skill) })
    case 'shift_overrun':
      return t('shift_overrun', { m: Math.max(1, mins(v.by_s)) })
    case 'driving_limit_exceeded':
      return t('drive_over', { m: Math.max(1, mins(v.over_s)) })
  }
}

export interface StopRef {
  vehicleId: string
  index: number
  activity: Activity
  route: EvaluatedRoute
}

/** job id → where and when it is served in the evaluated plan. */
export function stopIndex(routes: EvaluatedRoute[]): Map<string, StopRef> {
  const m = new Map<string, StopRef>()
  for (const r of routes)
    for (const a of r.activities)
      if (a.kind.type === 'stop') m.set(a.kind.job_id, { vehicleId: r.vehicle_id, index: a.item_index, activity: a, route: r })
  return m
}

export const hasViolations = (a: Activity) => a.violations.length > 0

/** Renders a history entry label (Appendix F `EntryLabel` keys). */
export function labelText(label: { key: string; args: Record<string, string | undefined> }): string {
  const a = Object.fromEntries(Object.entries(label.args).map(([k, v]) => [k, v ?? '']))
  switch (label.key) {
    case 'optimize': {
      const mode = a.mode === 'regional' ? t('mode_regional') : a.mode === 'resequence' ? t('mode_resequence') : t('mode_global')
      return t('label_optimize', { ...a, mode })
    }
    case 'freeze':
      return a.vehicle ? t('label_freeze_breakdown', a) : t('label_freeze', a)
    case 'item_moved':
      return t('label_item_moved', { ...a, item: a.item === 'break' ? t('break') : t('reload') })
    case 'baseline': case 'move': case 'unassign': case 'new_trip': case 'break_added': case 'reload_added':
    case 'item_removed': case 'pin': case 'unpin': case 'reset': case 'inject':
      return t(`label_${label.key}` as Parameters<typeof t>[0], a)
    default:
      return label.key
  }
}
