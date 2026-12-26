import { useId } from 'react';

/**
 * Marca do SYNC: dois anéis que se cruzam. O laranja é este computador, e o azul é o outro.
 * O mesmo desenho gera os ícones do aplicativo em src-tauri/icons.
 */
export function SyncMark({ size = 28 }: { size?: number }) {
  const id = useId().replace(/:/g, '');
  return <svg className="sync-mark" width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" focusable="false">
    <defs>
      <radialGradient id={`${id}-tile`} cx="34%" cy="8%" r="95%">
        <stop stopColor="#4a1f10" />
        <stop offset=".55" stopColor="#16120f" />
        <stop offset="1" stopColor="#0a0b0d" />
      </radialGradient>
      <linearGradient id={`${id}-near`} gradientUnits="userSpaceOnUse" x1="11.8" y1="18.6" x2="38.6" y2="45.4">
        <stop stopColor="#ffb07a" />
        <stop offset="1" stopColor="#f04f14" />
      </linearGradient>
      <linearGradient id={`${id}-far`} x1="0" y1="0" x2="1" y2="1">
        <stop stopColor="#9cc6ff" />
        <stop offset="1" stopColor="#7a6cf0" />
      </linearGradient>
    </defs>
    <rect x="1" y="1" width="62" height="62" rx="15" fill={`url(#${id}-tile)`} stroke="#ffffff" strokeOpacity=".16" />
    <g fill="none" strokeWidth="4">
      <circle cx="25.2" cy="32" r="13.4" stroke={`url(#${id}-near)`} />
      <circle cx="38.8" cy="32" r="13.4" stroke={`url(#${id}-far)`} />
      {/* O anel laranja volta a passar por cima no cruzamento do alto: os dois ficam entrelaçados. */}
      <path d="M27.53 18.8A13.4 13.4 0 0 1 35.76 23.75" stroke={`url(#${id}-near)`} />
    </g>
  </svg>;
}
