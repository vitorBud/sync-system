export const setups = [
  { id: 'windows-desktop', label: 'PC gamer', detail: 'Computador de mesa com Windows' },
  { id: 'windows-notebook', label: 'Notebook Windows', detail: 'Notebook comum ou gamer' },
  { id: 'mac', label: 'Mac', detail: 'MacBook, iMac ou Mac mini' },
] as const;

export type Setup = typeof setups[number];
const storageKey = 'sync.local-setup';

export function readLocalSetup() {
  try {
    const id = localStorage.getItem(storageKey);
    return setups.find(setup => setup.id === id);
  } catch {
    return undefined;
  }
}

export function saveLocalSetup(setup: Setup) {
  try {
    localStorage.setItem(storageKey, setup.id);
  } catch {
    // Keep the selection available for this session.
  }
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

export function SetupPicker({ current, onSelect, onCancel }: {
  current?: Setup;
  onSelect: (setup: Setup) => void;
  onCancel: () => void;
}) {
  return <section className="card setup-picker" aria-labelledby="setup-picker-title">
    <div>
      <h1 id="setup-picker-title">Qual dispositivo você está usando?</h1>
      <p>Vamos identificar este computador no mapa do seu setup.</p>
    </div>
    <div className="setup-choices">
      {setups.map(setup => <button key={setup.id} type="button" className="setup-choice"
        aria-pressed={current?.id === setup.id} onClick={() => onSelect(setup)}>
        <SetupIcon setup={setup} />
        <strong>{setup.label}</strong>
        <span>{setup.detail}</span>
      </button>)}
    </div>
    {current && <button type="button" className="soft-btn" onClick={onCancel}>Cancelar</button>}
  </section>;
}
