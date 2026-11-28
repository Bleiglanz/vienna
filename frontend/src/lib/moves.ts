// Edit requests for drag-and-drop, shared by the tour tree and the Gantt chart.
import type { EditOp, RouteItem, ShiftState } from '../types/generated'

export interface Source {
  vehicleId: string | null // null = unassigned pool
  index: number
}

export type Target =
  | { kind: 'before'; vehicleId: string; index: number } // insert before the item at `index` of the ORIGINAL route
  | { kind: 'end'; vehicleId: string }
  | { kind: 'new_trip'; vehicleId: string }
  | { kind: 'pool' }

/** `to_index` is counted after removing the dragged item (Appendix E 15). */
export function toIndexAfterRemoval(sameRoute: boolean, fromIndex: number, beforeIndex: number): number {
  return sameRoute && fromIndex < beforeIndex ? beforeIndex - 1 : beforeIndex
}

export function moveOp(from: Source, target: Target, routeLen: (vehicleId: string) => number): EditOp {
  const base = { from: { vehicle_id: from.vehicleId, index: from.index } }
  switch (target.kind) {
    case 'pool':
      return { op: 'move_item', ...base, to_vehicle_id: null, to_index: 0, to_new_trip: false }
    case 'new_trip':
      return { op: 'move_item', ...base, to_vehicle_id: target.vehicleId, to_index: 0, to_new_trip: true }
    case 'end': {
      const same = from.vehicleId === target.vehicleId
      const len = routeLen(target.vehicleId)
      return { op: 'move_item', ...base, to_vehicle_id: target.vehicleId, to_index: same ? len - 1 : len, to_new_trip: false }
    }
    case 'before': {
      const same = from.vehicleId === target.vehicleId
      return {
        op: 'move_item', ...base, to_vehicle_id: target.vehicleId,
        to_index: toIndexAfterRemoval(same, from.index, target.index), to_new_trip: false,
      }
    }
  }
}

/** True when the move would not change anything (dropping an item onto its own slot). */
export function isNoop(from: Source, target: Target): boolean {
  if (target.kind !== 'before' || from.vehicleId !== target.vehicleId) return false
  return target.index === from.index || target.index === from.index + 1
}

/** Client pre-checks K1 and K5 (S12.6, S18.2): returns a reason or null. */
export function precheck(
  item: RouteItem | undefined,
  from: Source,
  target: Target,
  shift: ShiftState,
): { rule: 'K1' | 'K5'; vehicle?: string; job?: string } | null {
  if (from.vehicleId && from.index < (shift.locked[from.vehicleId]?.length ?? 0)) return { rule: 'K1', vehicle: from.vehicleId }
  if (target.kind === 'before' && target.index < (shift.locked[target.vehicleId]?.length ?? 0)) return { rule: 'K1', vehicle: target.vehicleId }
  if (item?.type === 'stop') {
    const pin = shift.pinned[item.job_id]
    const toVehicle = target.kind === 'pool' ? null : target.vehicleId
    if (pin && pin !== toVehicle) return { rule: 'K5', vehicle: pin, job: item.job_id }
  }
  return null
}

/** Insertion index from a time position: items whose activity starts before `t`, never inside the prefix. */
export function indexAtTime(starts: number[], t: number, prefixLen: number): number {
  let n = 0
  for (const s of starts) if (s < t) n++
  return Math.max(n, prefixLen)
}
