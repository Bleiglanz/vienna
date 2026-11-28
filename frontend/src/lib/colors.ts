export const VEHICLE_COLORS = ['#38BDF8', '#10B981', '#F59E0B', '#A78BFA', '#FB7185', '#A3E635'] as const
export const vehicleColor = (i: number): string => VEHICLE_COLORS[i % VEHICLE_COLORS.length] ?? '#38BDF8'
export const C = {
  bg: '#060911', panel: '#0C121E', elev: '#131C2E', line: '#1E293B', text: '#E2E8F0', text2: '#94A3B8',
  muted: '#64748B', ok: '#10B981', wait: '#64748B', brk: '#3B82F6', warn: '#F59E0B', bad: '#EF4444',
  locked: '#475569', reload: '#22D3EE', rush: '#FBBF24', disabledStripe: '#7F1D1D', pin: '#E2E8F0',
  districtLine: '#2B3A55', districtNum: '#64748B', building: '#0F1726', buildingLine: '#1B2740',
  frozen: 'rgba(15, 23, 42, 0.55)', frozenLine: '#94A3B8', focus2: '#38BDF8',
} as const
