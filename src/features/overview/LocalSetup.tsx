import { useSyncExternalStore } from 'react';

export const setups = [
  { id: 'windows-desktop', label: 'PC gamer', detail: 'Computador de mesa com Windows' },
  { id: 'windows-notebook', label: 'Notebook Windows', detail: 'Notebook comum ou gamer' },
  { id: 'mac', label: 'Mac', detail: 'MacBook, iMac ou Mac mini' },
] as const;

export type Setup = typeof setups[number];
const storageKey = 'sync.local-setup';

export function computerSetup(name: string) {
  const [desktop, notebook, mac] = setups;
  if (/\b(mac(?:book|os)?|imac)\b/i.test(name)) return mac;
  if (/\b(notebook|laptop|note|avell)\b/i.test(name)) return notebook;
  if (/\b(pc|desktop)\b/i.test(name)) return desktop;
}

const listeners = new Set<() => void>();
// Sem armazenamento, a escolha vale enquanto o SYNC estiver aberto.
let session: Setup | undefined;

export function readLocalSetup() {
  try {
    const id = localStorage.getItem(storageKey);
    return setups.find(setup => setup.id === id) ?? session;
  } catch {
    return session;
  }
}

export function saveLocalSetup(setup: Setup) {
  session = setup;
  try {
    localStorage.setItem(storageKey, setup.id);
  } catch {
    // Keep the selection available for this session.
  }
  listeners.forEach(notify => notify());
}

function subscribe(notify: () => void) {
  listeners.add(notify);
  return () => { listeners.delete(notify); };
}

/** O tipo deste computador, igual em todas as telas abertas. */
export function useLocalSetup() {
  return useSyncExternalStore(subscribe, readLocalSetup);
}

export function SetupIcon({ setup }: { setup?: Setup }) {
  return <svg viewBox="0 0 32 32" fill="none" stroke="currentColor" strokeWidth="1.6"
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    {!setup && <>
      <rect x="4" y="6" width="24" height="16" rx="2" />
      <path d="M16 22v5m-5 0h10" />
    </>}
    {setup?.id === 'windows-desktop' && <>
      <rect x="3" y="6" width="18" height="13" rx="2" />
      <path d="M12 19v5m-5 0h10m7-16h5v16h-5zm2 4h1m-1 4h1" />
    </>}
    {setup?.id === 'windows-notebook' && <>
      <rect x="6" y="6" width="20" height="15" rx="2" />
      <path d="M6 21 3 25h26l-3-4m-13 2h6" />
    </>}
    {setup?.id === 'mac' && <>
      <rect x="4" y="5" width="24" height="17" rx="2" />
      <path d="M4 18h24m-12 4v5m-5 0h10" />
      <circle cx="16" cy="20" r=".4" />
    </>}
  </svg>;
}

export function SetupPicker({ current, onSelect }: {
  current?: Setup;
  onSelect: (setup: Setup) => void;
}) {
  return <div className="setup-choices">
    {setups.map(setup => <button key={setup.id} type="button" className="setup-choice"
      aria-pressed={current?.id === setup.id} onClick={() => onSelect(setup)}>
      <SetupIcon setup={setup} />
      <span>
        <strong>{setup.label}</strong>
        <small>{setup.detail}</small>
      </span>
    </button>)}
  </div>;
}
