import { describe, expect, it } from 'vitest'
import { indexAtTime, isNoop, moveOp, precheck, toIndexAfterRemoval } from './moves'

const len = (v: string) => (v === 'T1' ? 5 : 3)

describe('moves', () => {
  it('counts to_index after removal in both directions', () => {
    expect(toIndexAfterRemoval(true, 0, 3)).toBe(2)
    expect(toIndexAfterRemoval(true, 4, 1)).toBe(1)
    expect(toIndexAfterRemoval(false, 0, 3)).toBe(3)
  })
  it('builds move ops for every target', () => {
    expect(moveOp({ vehicleId: 'T1', index: 1 }, { kind: 'before', vehicleId: 'T1', index: 4 }, len)).toMatchObject({ to_vehicle_id: 'T1', to_index: 3 })
    expect(moveOp({ vehicleId: 'T1', index: 1 }, { kind: 'end', vehicleId: 'T1' }, len)).toMatchObject({ to_index: 4 })
    expect(moveOp({ vehicleId: 'T1', index: 1 }, { kind: 'end', vehicleId: 'T2' }, len)).toMatchObject({ to_index: 3 })
    expect(moveOp({ vehicleId: null, index: 0 }, { kind: 'new_trip', vehicleId: 'V1' }, len)).toMatchObject({ to_new_trip: true, to_vehicle_id: 'V1' })
    expect(moveOp({ vehicleId: 'V1', index: 2 }, { kind: 'pool' }, len)).toMatchObject({ to_vehicle_id: null })
  })
  it('tree and Gantt produce identical requests for the same move', () => {
    // Gantt: T2 activities start at 100, 200, 300; pointer at 250 → before index 2
    const fromGantt = moveOp({ vehicleId: 'T1', index: 0 }, { kind: 'before', vehicleId: 'T2', index: indexAtTime([100, 200, 300], 250, 0) }, len)
    // Tree: dropped on the row with index 2 of T2
    const fromTree = moveOp({ vehicleId: 'T1', index: 0 }, { kind: 'before', vehicleId: 'T2', index: 2 }, len)
    expect(fromGantt).toEqual(fromTree)
    // same tour, later position
    const g2 = moveOp({ vehicleId: 'T2', index: 0 }, { kind: 'before', vehicleId: 'T2', index: indexAtTime([100, 200, 300], 350, 0) }, len)
    const t2 = moveOp({ vehicleId: 'T2', index: 0 }, { kind: 'end', vehicleId: 'T2' }, len)
    expect(g2).toEqual(t2)
  })
  it('never inserts inside the locked prefix and detects no-ops', () => {
    expect(indexAtTime([100, 200, 300], 50, 2)).toBe(2)
    expect(isNoop({ vehicleId: 'T1', index: 2 }, { kind: 'before', vehicleId: 'T1', index: 3 })).toBe(true)
    expect(isNoop({ vehicleId: 'T1', index: 2 }, { kind: 'before', vehicleId: 'T2', index: 3 })).toBe(false)
  })
  it('pre-checks K1 and K5', () => {
    const shift = { frozen_at: 100, locked: { T1: [{ type: 'stop' as const, job_id: 'A' }] }, onboard: {}, disabled: {}, pinned: { B: 'T2' } }
    expect(precheck({ type: 'stop', job_id: 'A' }, { vehicleId: 'T1', index: 0 }, { kind: 'pool' }, shift)?.rule).toBe('K1')
    expect(precheck({ type: 'stop', job_id: 'C' }, { vehicleId: 'T2', index: 0 }, { kind: 'before', vehicleId: 'T1', index: 0 }, shift)?.rule).toBe('K1')
    expect(precheck({ type: 'stop', job_id: 'B' }, { vehicleId: 'T2', index: 0 }, { kind: 'end', vehicleId: 'T1' }, shift)?.rule).toBe('K5')
    expect(precheck({ type: 'stop', job_id: 'B' }, { vehicleId: 'T2', index: 0 }, { kind: 'end', vehicleId: 'T2' }, shift)).toBeNull()
  })
})
