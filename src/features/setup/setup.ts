export const steps = [
  { id: 'computer', title: 'Este computador' },
  { id: 'connect', title: 'SYNC Connect' },
  { id: 'pairing', title: 'Parear outro computador' },
  { id: 'folders', title: 'Pastas da Memória' },
  { id: 'startup', title: 'Início com o sistema' },
] as const;
export type StepId = typeof steps[number]['id'];

type Known = {
  seen: boolean; identified: boolean; computers: number; connectEnabled: boolean; connectName: string; peers: number;
  memoryEnabled: boolean;
};

/** Só numa instalação sem nada configurado. Quem atualiza não precisa passar por aqui. */
export function isNewInstallation(known: Known) {
  return !known.seen && !known.identified && known.computers === 0 && !known.connectEnabled && !known.connectName
    && known.peers === 0 && !known.memoryEnabled;
}

const storageKey = 'sync.initial-setup';
let seenNow = false;

export function setupSeen() {
  try { return seenNow || localStorage.getItem(storageKey) === 'seen'; } catch { return seenNow; }
}

export function markSetupSeen() {
  seenNow = true;
  try { localStorage.setItem(storageKey, 'seen'); } catch { /* Vale enquanto o SYNC estiver aberto. */ }
}
