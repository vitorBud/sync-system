const paths = {
  overview: 'm3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M10 21v-6h4v6',
  devices: 'M4 5h16v11H4z M8 20h8 M12 16v4',
  memory: 'M12 6a3 3 0 0 0-5.8-1.1A4 4 0 0 0 4 10a4 4 0 0 0 .4 6.3A4 4 0 0 0 8 20a4 4 0 0 0 4-2V6Zm0 0a3 3 0 0 1 5.8-1.1A4 4 0 0 1 20 10a4 4 0 0 1-.4 6.3A4 4 0 0 1 16 20a4 4 0 0 1-4-2 M6 10c0 2 1 3 3 3 M18 10c0 2-1 3-3 3 M8 6v1 M16 6v1',
  assistant: 'M5 4h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-7l-5 4v-4H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M12 7l1 2.6 2.6 1-2.6 1-1 2.6-1-2.6-2.6-1 2.6-1z',
  timeline: 'M2 13c5 0 4-6 9-6s5 9 11 9 M7 9h.01 M16 12h.01',
  shield: 'M12 3c2 2 5 3 8 3v6c0 4-3 7-8 9-5-2-8-5-8-9V6c3 0 6-1 8-3z M9 12l2 2 4-4',
  code: 'm8 7-5 5 5 5m8-10 5 5-5 5m-3-13-2 16',
  file: 'M6 3h8l4 4v14H6V3zm8 0v5h4m-9 5h6m-6 4h6',
  folder: 'M3 6h6l2 2h10v11H3z M12 17v-5 m-2.5 2.5 2.5-2.5 2.5 2.5',
  branch: 'M8 7a2 2 0 1 0 0-4 2 2 0 0 0 0 4zm0 14a2 2 0 1 0 0-4 2 2 0 0 0 0 4zm8-10a2 2 0 1 0 0-4 2 2 0 0 0 0 4z M8 7v10m0-2c0-4 8-1 8-4',
  workspace: 'M3 8h18v11H3z M9 8V5h6v3 M3 13h18 M12 11.5v3',
  storage: 'M4 14h16v6H4z M4 14 7 4h10l3 10 M16.5 17h.01 M7.5 17h5',
  games: 'M6 8h12c2 0 3 2 4 6 .5 2-1.5 4-3 3l-3-2H8l-3 2c-1.5 1-3.5-1-3-3 1-4 2-6 4-6z M7 10v4 M5 12h4 M16 12h.01 M19 12h.01',
  automations: 'M13 2 4 14h7l-1 8 10-12h-8z',
  guides: 'M12 6C9 4 6 4 3 5v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1z M12 6v14',
  settings: 'm10 3-.7 2.1-1.7 1L5.4 5.7 3.4 9l1.5 1.6v2.8L3.4 15l2 3.3 2.2-.4 1.7 1 .7 2.1h4l.7-2.1 1.7-1 2.2.4 2-3.3-1.5-1.6v-2.8L20.6 9l-2-3.3-2.2.4-1.7-1L14 3z M15 12a3 3 0 1 0-6 0 3 3 0 0 0 6 0z',
  search: 'M16.5 10.5a6 6 0 1 1-12 0 6 6 0 0 1 12 0z M15 15l5 5',
  minimize: 'M5 12h14',
  maximize: 'M5 5h14v14H5z',
  restore: 'M8 5h11v11 M5 8h11v11H5z',
  close: 'm6 6 12 12 M18 6 6 18',
  chevron: 'm6 9 6 6 6-6',
  quit: 'M12 5H5v14h7 M9 12h11 M16 8l4 4-4 4',
  updates: 'M12 3v12 m-4-4 4 4 4-4 M5 15v5h14v-5',
  info: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z M12 11v5 M12 8h.01',
  add: 'M12 5v14 M5 12h14',
  map: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M12 3v5 M12 16v5 M3 12h5 M16 12h5 M12 2h.01 M12 22h.01 M2 12h.01 M22 12h.01',
  list: 'M8 6h12 M8 12h12 M8 18h12 M4 6h.01 M4 12h.01 M4 18h.01',
  connect: 'M13 5h6v6 M19 5l-8 8 M10 6H5v13h13v-5',
  edit: 'm5 16 10-10 3 3-10 10H5z M13.5 7.5l3 3',
  remove: 'M5 7h14 M9 7V4h6v3 M7 7l1 13h8l1-13 M10 10v6 M14 10v6',
  eye: 'M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z',
  eyeOff: 'm3 3 18 18 M10 6.2c.6-.1 1.3-.2 2-.2 6.4 0 10 6 10 6a17 17 0 0 1-3.2 3.6 M6 8A18 18 0 0 0 2 12s3.6 6 10 6c1.2 0 2.3-.2 3.4-.6 M10 10a3 3 0 0 0 4 4',
  send: 'M12 20V8 m-5 5 5-5 5 5 M5 4h14',
  power: 'M12 3v8 M6.4 6.6a8 8 0 1 0 11.2 0',
  copy: 'M9 9h11v12H9z M6 15H4V3h12v2',
  clipboard: 'M9 5H6v16h12V5h-3 M9 3h6v4H9z M9 12h6 M9 16h4',
  sync: 'M20 11a8 8 0 0 0-14.6-4.5 M4 3v4h4 M4 13a8 8 0 0 0 14.6 4.5 M20 21v-4h-4',
  share: 'M18 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zm12 7a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M8.6 13.5l6.8 4 M15.4 6.5l-6.8 4',
  route: 'M6 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4zm12-10a2 2 0 1 0 0-4 2 2 0 0 0 0 4z M6 15V9a4 4 0 0 1 4-4h6 M18 9v6a4 4 0 0 1-4 4H8',
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name }: { name: IconName }) {
  return <svg className="ui-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
    <path d={paths[name]} />
  </svg>;
}
