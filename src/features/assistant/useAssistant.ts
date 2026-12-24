import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { native } from '../../platform/window';
import { assistantApi, errorText, type Conversation, type Live, type Opened, type Status } from './api';

/** Prazo do cartão no relógio desta janela, para a contagem não depender do relógio do sistema. */
export type LiveNow = Live & { receivedAt: number };
const now = (live: Live | null): LiveNow | null => live && { ...live, receivedAt: performance.now() };

export function useAssistant() {
  const [status, setStatus] = useState<Status>();
  const [conversations, setConversations] = useState<Conversation[]>();
  const [term, setTerm] = useState('');
  const [selected, setSelected] = useState<string | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [live, setLive] = useState<LiveNow | null>(null);
  const [error, setError] = useState('');
  const latest = useRef({ selected, term });
  latest.current = { selected, term };

  const fail = useCallback((cause: unknown) => setError(errorText(cause)), []);

  const list = useCallback(async () => {
    const asked = latest.current.term;
    const found = await assistantApi.conversations(asked);
    if (latest.current.term === asked) setConversations(found);
  }, []);

  const read = useCallback(async () => {
    const id = latest.current.selected;
    if (!id) { setOpened(null); return; }
    const value = await assistantApi.read(id);
    if (latest.current.selected === id) setOpened(value);
  }, []);

  const refresh = useCallback(async () => {
    const value = await assistantApi.status();
    setStatus(value);
    setLive(now(value.live));
  }, []);

  useEffect(() => {
    if (!native) return;
    let active = true;
    const disposers: (() => void)[] = [];
    const keep = (listening: Promise<() => void>) => void listening
      .then(dispose => { if (active) disposers.push(dispose); else dispose(); }).catch(() => {});
    keep(listen<Live | null>('assistant:live', event => setLive(now(event.payload))));
    keep(listen('assistant:changed', () => { void list().catch(fail); void read().catch(fail); }));
    void refresh().catch(fail);
    return () => { active = false; disposers.forEach(dispose => dispose()); };
  }, [fail, list, read, refresh]);

  useEffect(() => {
    if (!native) return;
    const timer = window.setTimeout(() => void list().catch(fail), term ? 150 : 0);
    return () => window.clearTimeout(timer);
  }, [term, list, fail]);

  useEffect(() => {
    if (native) void read().catch(cause => { setSelected(null); fail(cause); });
  }, [selected, read, fail]);

  const select = useCallback((id: string | null) => {
    setError('');
    setOpened(current => current?.conversation.id === id ? current : null);
    setSelected(id);
  }, []);

  return { status, setStatus, conversations, term, setTerm, selected, select, opened, live, error, setError, fail, list, read, refresh };
}
