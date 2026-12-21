import { useId } from 'react';

/**
 * Marca do SYNC: dois anéis de luz que se cruzam, como as esferas da Visão Geral.
 * O mesmo desenho gera os ícones do aplicativo em src-tauri/icons.
 */
export function SyncMark({ size = 28 }: { size?: number }) {
  const id = useId().replace(/:/g, '');
  return <svg className="sync-mark" width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" focusable="false">
    <defs>
      <radialGradient id={`${id}-tile`} cx="50%" cy="38%" r="70%">
        <stop stopColor="#123247" />
        <stop offset="1" stopColor="#050b12" />
      </radialGradient>
      <linearGradient id={`${id}-ring`} x1="0" y1="0" x2="1" y2="1">
        <stop stopColor="#d6f1fb" />
        <stop offset=".5" stopColor="#8fd0ef" />
        <stop offset="1" stopColor="#6fcfc4" />
      </linearGradient>
      <radialGradient id={`${id}-spark`}>
        <stop stopColor="#ffffff" />
        <stop offset=".35" stopColor="#c9f0fb" stopOpacity=".9" />
        <stop offset="1" stopColor="#8fd0ef" stopOpacity="0" />
      </radialGradient>
    </defs>
    <rect x="1" y="1" width="62" height="62" rx="16" fill={`url(#${id}-tile)`} stroke="#8fd0ef" strokeOpacity=".28" />
    <g fill="none" stroke={`url(#${id}-ring)`} strokeWidth="3.2">
      <circle cx="25.5" cy="32" r="13.5" />
      <circle cx="38.5" cy="32" r="13.5" opacity=".82" />
    </g>
    <circle cx="32" cy="20.2" r="5" fill={`url(#${id}-spark)`} />
    <circle cx="32" cy="43.8" r="5" fill={`url(#${id}-spark)`} />
  </svg>;
}
