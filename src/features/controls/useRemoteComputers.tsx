import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { native } from '../../platform/window';
import type { ConnectionAttempt } from '../../core/connectivity';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { connectRemoteComputer, probeLocalRustDesk, readRemoteComputers, relinkRemoteComputer, removeRemoteComputer, saveRemoteComputer, type RemoteDraft, type RemoteState } from './api';

type Directory = {
  remote?: RemoteState; loading: boolean; error: string; busy: boolean;
  attempts: Record<string, ConnectionAttempt>;
  refresh: (probe?: boolean) => Promise<void>;
  save: (draft: RemoteDraft) => Promise<void>;
  remove: (id: string) => Promise<void>;
  relink: (id: string, fingerprint: string) => Promise<void>;
  connect: (id: string) => Promise<void>;
};
const Remote = createContext<Directory | undefined>(undefined);

export function RemoteComputersProvider({ children }: { children: ReactNode }) {
  const [remote, setRemote] = useState<RemoteState>();
  const [loading, setLoading] = useState(native);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [attempts, setAttempts] = useState<Record<string, ConnectionAttempt>>({});
  const operation = useRef(false);
  const live = useRef(false);
  const read = useRef<Promise<void> | null>(null);
  const checkedClient = useRef(false);
  const revision = useRef(0);

  const refresh = useCallback(async (probe = false) => {
    if (!native || operation.current) return;
    if (read.current) return read.current;
    const requested = revision.current;
    setLoading(true);
    read.current = readRemoteComputers().then(async value => {
      if (live.current && requested === revision.current) { setRemote(value); setError(''); }
      if (value.clientInstalled && (!checkedClient.current || probe)) {
        checkedClient.current = true;
        const localId = await probeLocalRustDesk().catch(() => null);
        if (live.current) setRemote(current => current?.clientInstalled ? { ...current, localId } : current);
      } else if (!value.clientInstalled) {
        checkedClient.current = false;
      }
    }).catch(() => {
      if (live.current && requested === revision.current) setError('Não foi possível verificar os computadores cadastrados.');
    }).finally(() => {
      read.current = null;
      if (live.current) setLoading(false);
    });
    return read.current;
  }, []);

  useEffect(() => {
    live.current = true;
    void refresh();
    const resume = () => { void refresh(); };
    window.addEventListener('online', resume);
    window.addEventListener('focus', resume);
    return () => {
      live.current = false;
      window.removeEventListener('online', resume);
      window.removeEventListener('focus', resume);
    };
  }, [refresh]);

  async function run(task: () => Promise<void>) {
    if (operation.current) throw new Error('Outra ação de dispositivos está em andamento.');
    operation.current = true;
    setBusy(true);
    try { await task(); }
    finally { operation.current = false; setBusy(false); }
  }

  async function edit(task: () => Promise<RemoteState['settings']>) {
    await run(async () => {
      revision.current++;
      const settings = await task();
      setRemote(current => current && { ...current, settings });
    });
  }

  async function connect(id: string) {
    if (operation.current) return;
    await run(async () => {
      setAttempts(current => ({ ...current, [id]: { state: 'starting', message: 'Abrindo o RustDesk…' } }));
      try {
        await connectRemoteComputer(id);
        setAttempts(current => ({ ...current, [id]: { state: 'handedOff', message: 'Solicitação encaminhada. Confira a conexão na janela do RustDesk.' } }));
      } catch (error) {
        const message = typeof error === 'string' ? maskedText(error) : 'Não foi possível abrir o acesso remoto.';
        setAttempts(current => ({ ...current, [id]: { state: 'failed', message } }));
      }
    });
  }

  return <Remote.Provider value={{ remote, loading, error, busy, attempts, refresh, connect,
    save: draft => edit(() => saveRemoteComputer(draft)), remove: id => edit(() => removeRemoteComputer(id)),
    relink: (id, fingerprint) => edit(() => relinkRemoteComputer(id, fingerprint)),
  }}>{children}</Remote.Provider>;
}

export function useRemoteComputers() {
  const context = useContext(Remote);
  if (!context) throw new Error('RemoteComputersProvider indisponível');
  return context;
}
