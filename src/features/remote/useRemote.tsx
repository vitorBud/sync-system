import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { remoteApi, type Overview } from './api';
import { RemoteScreen } from './RemoteScreen';
import { RemoteStart } from './RemoteStart';

/** Computador escolhido, com o nome de exibição revisado. */
export type Target = { fingerprint: string; label: string };
type Session = Target & { control: boolean; audio: boolean; password: string; id: number };

const Remote = createContext<{
  overview?: Overview;
  /** Recebe o estado que um comando acabou de devolver. */
  accept: (overview: Overview) => void;
  refresh: () => void;
  /** Mostra o que será pedido. Nada é enviado antes da confirmação. */
  choose: (target: Target) => void;
}>({ accept() {}, refresh() {}, choose() {} });

export function RemoteProvider({ children }: { children: ReactNode }) {
  const [overview, setOverview] = useState<Overview>();
  const [target, setTarget] = useState<Target>();
  const [session, setSession] = useState<Session>();
  const latest = useRef(0);

  const refresh = useCallback(() => {
    const id = ++latest.current;
    void remoteApi.overview().then(next => { if (id === latest.current) setOverview(next); }).catch(() => {});
  }, []);
  const accept = useCallback((next: Overview) => { latest.current++; setOverview(next); }, []);

  useEffect(() => {
    // Uma tela recarregada não tem mais como mostrar a sessão que ficou aberta.
    if (native) void remoteApi.close().catch(() => {});
    refresh();
    window.addEventListener('focus', refresh);
    const stop = onBackendChange(['remote:changed', 'connect:changed'], refresh);
    return () => { latest.current++; window.removeEventListener('focus', refresh); stop(); };
  }, [refresh]);

  const value = useMemo(() => ({ overview, accept, refresh, choose: setTarget }), [overview, accept, refresh]);
  return <Remote.Provider value={value}>
    {children}
    {target && <RemoteStart target={target} dismiss={() => setTarget(undefined)}
      acceptsPassword={overview?.peers.find(peer => peer.fingerprint === target.fingerprint)?.acceptsPassword ?? null}
      start={(control, audio, password) => { setTarget(undefined); setSession({ ...target, control, audio, password, id: Date.now() }); }} />}
    {session && <RemoteScreen key={session.id} {...session} onClose={() => { setSession(undefined); refresh(); }}
      onAgain={() => {
        // A senha é digitada a cada acesso. Repetir sozinho também gastaria as tentativas.
        if (session.password) { setSession(undefined); setTarget({ fingerprint: session.fingerprint, label: session.label }); }
        else setSession({ ...session, id: Date.now() });
      }} />}
  </Remote.Provider>;
}

export function useRemote() { return useContext(Remote); }
