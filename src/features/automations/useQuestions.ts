import { useEffect, useState } from 'react';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { automationsApi, type Question } from './api';

export const onAutomationsChanged = (load: () => void) => onBackendChange(['automations:changed'], load);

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
