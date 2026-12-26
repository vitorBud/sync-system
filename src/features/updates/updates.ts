// O fluxo da atualização, sem React nem Tauri, para teste direto no Node.
// A assinatura do pacote é conferida pelo atualizador antes de qualquer troca. Se algo falhar, a
// versão instalada continua no lugar.

export type Progress = { event: 'Started'; data: { contentLength?: number } } | { event: 'Progress'; data: { chunkLength: number } } | { event: 'Finished' };
export type Release = {
  version: string;
  body?: string;
  downloadAndInstall: (onEvent: (event: Progress) => void) => Promise<void>;
};
export type Problem = 'offline' | 'signature' | 'place' | 'space' | 'unknown';
export type UpdateState = {
  phase: 'idle' | 'checking' | 'downloading' | 'installing' | 'ready';
  /** Versão nova encontrada, ou já instalada quando a fase é `ready`. */
  version: string;
  notes: string;
  progress: number | null;
  /** Só depois de a pessoa pedir a verificação. */
  latest: boolean;
  checkFailed: boolean;
  problem: Problem | null;
};
type Tools = {
  check: () => Promise<Release | null>;
  restart: () => Promise<void>;
  /** Chamado antes de instalar: no Windows, o SYNC fecha durante a instalação. */
  remember?: (version: string, notes: string) => void;
  now?: () => number;
};

/** Depois disso, a versão encontrada pode ter sido trocada por outra. */
const STALE_MS = 60 * 60_000;

export function problemOf(error: unknown): Problem {
  const text = String(error).toLowerCase();
  if (/signature|minisign|public key|verif/.test(text)) return 'signature';
  if (/no space|disk full|not enough space|os error 28|os error 112/.test(text)) return 'space';
  if (/read-only|permission denied|access is denied|not permitted|mount point|authentication failed|os error (1|5|13|30)\b/.test(text)) return 'place';
  if (/request|network|connect|timed? ?out|timeout|dns|download|http|status|decoding|fetch/.test(text)) return 'offline';
  return 'unknown';
}

export function createUpdates({ check, restart, remember, now = Date.now }: Tools) {
  let state: UpdateState = { phase: 'idle', version: '', notes: '', progress: null, latest: false, checkFailed: false, problem: null };
  let release: Release | null = null;
  let checkedAt = 0;
  const listeners = new Set<() => void>();
  const set = (change: Partial<UpdateState>) => {
    state = { ...state, ...change };
    listeners.forEach(listener => listener());
  };
  const busy = () => state.phase !== 'idle';

  /** A verificação automática fica em silêncio, inclusive quando falha. */
  async function look(manual = false) {
    if (busy() || (release && !manual)) return;
    if (manual) set({ phase: 'checking', latest: false, checkFailed: false, problem: null });
    try {
      const found = await check();
      // A pessoa pode ter começado a instalar enquanto a verificação automática rodava.
      if (!manual && busy()) return;
      release = found;
      checkedAt = now();
      set({ version: found?.version ?? '', notes: found?.body ?? '', latest: manual && !found });
    } catch {
      if (manual) set({ checkFailed: true });
    } finally {
      if (manual) set({ phase: 'idle' });
    }
  }

  async function install() {
    let chosen = release;
    if (busy() || !chosen) return;
    const retry = state.problem !== null;
    set({ phase: 'downloading', progress: null, problem: null, checkFailed: false });
    try {
      if (retry || now() - checkedAt > STALE_MS) {
        chosen = release = await check();
        checkedAt = now();
        set({ version: chosen?.version ?? '', notes: chosen?.body ?? '' });
        if (!chosen) { set({ phase: 'idle', latest: true }); return; }
      }
      remember?.(chosen.version, chosen.body ?? '');
      let total = 0;
      let received = 0;
      await chosen.downloadAndInstall(event => {
        if (event.event === 'Started') total = event.data.contentLength ?? 0;
        if (event.event === 'Progress' && total > 0) {
          received += event.data.chunkLength;
          const progress = Math.min(100, Math.floor(received / total * 100));
          if (progress !== state.progress) set({ progress });
        }
        if (event.event === 'Finished') set({ phase: 'installing', progress: null });
      });
      release = null;
      set({ phase: 'ready', progress: null });
    } catch (error) {
      set({ phase: 'idle', progress: null, problem: problemOf(error) });
    }
  }

  async function reopen() {
    if (state.phase !== 'ready') return;
    try { await restart(); } catch { set({ problem: 'unknown' }); }
  }

  return {
    look, install, reopen,
    read: () => state,
    subscribe: (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; },
  };
}

export type NoteLine = { kind: 'title' | 'item' | 'text'; text: string };

/** As notas chegam em Markdown, pela internet. Aqui viram só linhas de texto, sem HTML nem links. */
export function noteLines(notes: string): NoteLine[] {
  return notes.slice(0, 20_000).split(/\r?\n/).map(line => line.trim()).filter(line => line && !/^(-{3,}|={3,})$/.test(line)).slice(0, 80).map(line => {
    const kind = /^#{1,6}\s/.test(line) ? 'title' : /^[-*+]\s/.test(line) ? 'item' : 'text';
    const text = line.replace(/^(#{1,6}|[-*+])\s+/, '').replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/(\*\*|__|`)/g, '').slice(0, 600);
    return { kind, text } as NoteLine;
  });
}
