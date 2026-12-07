const paths = {
  overview: 'm3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M10 21v-6h4v6',
  devices: 'M4 5h16v11H4z M8 20h8 M12 16v4',
  games: 'M6 8h12c2 0 3 2 4 6 .5 2-1.5 4-3 3l-3-2H8l-3 2c-1.5 1-3.5-1-3-3 1-4 2-6 4-6z M7 10v4 M5 12h4 M16 12h.01 M19 12h.01',
  automations: 'M13 2 4 14h7l-1 8 10-12h-8z',
  guides: 'M12 6C9 4 6 4 3 5v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1z M12 6v14',
  settings: 'M4 7h16 M4 17h16 M9 4v6 M15 14v6',
  sidebar: 'M4 4h16v16H4z M9 4v16',
  grip: 'M9 6h.01 M15 6h.01 M9 12h.01 M15 12h.01 M9 18h.01 M15 18h.01',
  search: 'M16.5 10.5a6 6 0 1 1-12 0 6 6 0 0 1 12 0z M15 15l5 5',
  minimize: 'M5 12h14',
  maximize: 'M5 5h14v14H5z',
  restore: 'M8 5h11v11 M5 8h11v11H5z',
  close: 'm6 6 12 12 M18 6 6 18',
  updates: 'M12 3v12 m-4-4 4 4 4-4 M5 15v5h14v-5',
  info: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z M12 11v5 M12 8h.01',
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name }: { name: IconName }) {
  return <svg className="ui-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
    <path d={paths[name]} />
  </svg>;
}
