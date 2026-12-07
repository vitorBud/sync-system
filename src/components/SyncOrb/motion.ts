export const orbMotions = [
  { value: 'system', label: 'Acompanhar o sistema' },
  { value: 'reduced', label: 'Reduzido' },
  { value: 'off', label: 'Desativado' },
] as const;

export type OrbMotion = typeof orbMotions[number]['value'];
const motionKey = 'sync.orb.motion';

export function readOrbMotion(): OrbMotion {
  try {
    const saved = localStorage.getItem(motionKey);
    if (saved === 'reduced' || saved === 'off') return saved;
  } catch { /* Keep the default when storage is unavailable. */ }
  return 'system';
}

export function saveOrbMotion(motion: OrbMotion) {
  try {
    localStorage.setItem(motionKey, motion);
  } catch { /* Keep the choice for this session. */ }
}
