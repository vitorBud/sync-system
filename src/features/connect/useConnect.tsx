import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import { listen } from '@tauri-apps/api/event';
import { native } from '../../platform/window';
import { connectApi, connectError, type ConnectStatus } from './api';

const Connect = createContext<{ status?: ConnectStatus; error?: string; refresh: () => void }>({ refresh() {} });

export function ConnectProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<ConnectStatus>();
  const [error, setError] = useState<string>();
  const [request, setRequest] = useState(0);
  useEffect(() => {
    if (!native) return;
    let active = true;
    let latest = 0;
    let timer: number | undefined;
    let dispose: (() => void) | undefined;
    const load = () => {
      const id = ++latest;
      void connectApi.status().then(result => {
        if (active && id === latest) { setStatus(result); setError(undefined); }
      }).catch(cause => {
        if (active && id === latest) { setStatus(undefined); setError(connectError(cause)); }
      });
    };
    load();
    void listen('connect:changed', () => {
      if (timer !== undefined) return;
      timer = window.setTimeout(() => { timer = undefined; load(); }, 120);
    }).then(unlisten => { if (active) dispose = unlisten; else unlisten(); }).catch(() => {});
    return () => { active = false; dispose?.(); window.clearTimeout(timer); };
  }, [request]);
  return <Connect.Provider value={{ status, error, refresh: () => setRequest(value => value + 1) }}>{children}</Connect.Provider>;
}

export function useConnect() { return useContext(Connect); }
