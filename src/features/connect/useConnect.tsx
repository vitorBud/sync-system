import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { listen } from '@tauri-apps/api/event';
import { native } from '../../platform/window';
import { connectApi, connectError, type ConnectStatus } from './api';

const Connect = createContext<{ status?: ConnectStatus; error?: string; storageFailed?: boolean; refresh: () => void }>({ refresh() {} });

export function ConnectProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<ConnectStatus>();
  const [error, setError] = useState<string>();
  const [storageFailed, setStorageFailed] = useState(false);
  const loadStatus = useRef<() => void>(() => {});
  const refresh = useCallback(() => loadStatus.current(), []);
  useEffect(() => {
    if (!native) return;
    let active = true;
    let latest = 0;
    let timer: number | undefined;
    let dispose: (() => void) | undefined;
    const load = () => {
      const id = ++latest;
      void connectApi.status().then(result => {
        if (active && id === latest) { setStatus(result); setError(undefined); setStorageFailed(false); }
      }).catch(cause => {
        if (active && id === latest) {
          setStatus(current => current && { ...current,
            privateListenerReady: false,
            peers: current.peers.map(peer => ({ ...peer, state: 'offline', route: null, operationsReady: false, syncing: false })),
          });
          setError(connectError(cause));
          setStorageFailed(cause === 'storageUnavailable');
        }
      });
    };
    loadStatus.current = load;
    load();
    window.addEventListener('online', load);
    window.addEventListener('focus', load);
    void listen('connect:changed', () => {
      if (timer !== undefined) return;
      timer = window.setTimeout(() => { timer = undefined; load(); }, 120);
    }).then(unlisten => {
      if (!active) { unlisten(); return; }
      dispose = unlisten;
      load();
    }).catch(() => {});
    return () => {
      active = false;
      window.removeEventListener('online', load);
      window.removeEventListener('focus', load);
      loadStatus.current = () => {};
      dispose?.();
      window.clearTimeout(timer);
    };
  }, []);
  return <Connect.Provider value={{ status, error, storageFailed, refresh }}>{children}</Connect.Provider>;
}

export function useConnect() { return useContext(Connect); }
