import { useEffect, useState } from 'react';
import { native } from '../../platform/window';
import { automationsApi, type Question } from './api';

/** Chama `load` quando as automações mudam, juntando avisos muito próximos. */
export function onAutomationsChanged(load: () => void) {
  if (!native) return () => {};
  let active = true;
  let timer: number | undefined;
  let dispose: (() => void) | undefined;
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    const unlisten = await listen('automations:changed', () => {
      if (timer !== undefined || !active) return;
      timer = window.setTimeout(() => { timer = undefined; load(); }, 120);
    });
    if (!active) { unlisten(); return; }
    dispose = unlisten;
    // Cobre o que mudou enquanto a escuta era registrada.
    load();
  }).catch(() => {});
  return () => { active = false; window.clearTimeout(timer); dispose?.(); };
}

/** Perguntas de automações em execução, em qualquer tela. */
export function useAutomationQuestions() {
  const [questions, setQuestions] = useState<Question[]>([]);
  useEffect(() => {
    if (!native) return;
    let latest = 0;
    const load = () => {
      const id = ++latest;
      void automationsApi.live().then(live => { if (id === latest) setQuestions(live.questions); }).catch(() => {});
    };
    load();
    const stop = onAutomationsChanged(load);
    return () => { latest = -1; stop(); };
  }, []);
  return questions;
}
