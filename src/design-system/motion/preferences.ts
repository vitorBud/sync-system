export const motionModes = [
  { value: 'automatic', label: 'Automático' },
  { value: 'full', label: 'Completo' },
  { value: 'economy', label: 'Econômico' },
  { value: 'reduced', label: 'Reduzido' },
] as const;

export type MotionMode = typeof motionModes[number]['value'];
export type MotionPreference = MotionMode | 'off';

export const motionKey = 'sync.orb.motion';
export const motionQuery = '(prefers-reduced-motion: reduce)';

export function parseMotionPreference(value: string | null): MotionPreference {
  if (value === 'off' || value === 'full' || value === 'economy' || value === 'reduced') return value;
  return 'automatic';
}

export function effectiveMotion(mode: MotionPreference, systemReduced: boolean): MotionPreference {
  return systemReduced && mode !== 'off' ? 'reduced' : mode;
}
