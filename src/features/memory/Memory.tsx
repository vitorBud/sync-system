import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Icon } from '../../components/layout/Icon';
import { native } from '../../platform/window';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryExplorer } from './MemoryExplorer';
import { MemoryPreferences } from './MemoryPreferences';
import { formatDuration } from './time';
import type { MemoryPreferences as Preferences, MemoryStatus } from './types';
import './memory.css';
import './neural.css';
import './memoryViews.css';

type StorageState = { kind: 'web' } | { kind: 'loading' } | { kind: 'available'; status: MemoryStatus }
  | { kind: 'unavailable'; error: string };

export function Memory({ onNavigate }: { onNavigate: (page: 'devices' | 'games') => void }) {
  const [storage, setStorage] = useState<StorageState>({ kind: native ? 'loading' : 'web' });
  const [attempt, setAttempt] = useState(0);
  const [revision, setRevision] = useState(0);
  const [liveRevision, setLiveRevision] = useState(0);
  const [privacy, setPrivacy] = useState<'preferences' | 'consent'>();
  const privacyButton = useRef<HTMLButtonElement>(null);
  const privacyRevision = useRef(0);

  useEffect(() => {
    if (!native) return;
    let active = true;
    let timer: number | undefined;
    async function fetchStatus(remaining: number, retry: boolean) {
      try {
        const result = await (retry ? memoryApi.retry() : memoryApi.status());
        if (!active) return;
        switch (result.database.state) {
          case 'available': setStorage({ kind: 'available', status: result }); break;
          case 'unavailable': setStorage({ kind: 'unavailable', error: memoryErrorMessage(
            result.database.reason, 'Não foi possível abrir o armazenamento local.') }); break;
          case 'initializing':
            if (remaining > 0) timer = window.setTimeout(() => void fetchStatus(remaining - 1, false), 300);
            else setStorage({ kind: 'unavailable', error: 'A inicialização do armazenamento demorou mais que o esperado.' });
            break;
        }
      } catch (error) {
        if (active) setStorage({ kind: 'unavailable', error: memoryErrorMessage(error, 'Não foi possível consultar o armazenamento local.') });
      }
    }
    void fetchStatus(10, attempt > 0);
    return () => { active = false; window.clearTimeout(timer); };
  }, [attempt]);

  useEffect(() => {
    if (!native) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    let timer: number | undefined;
    let historyChanged = false;
    let pending = false;
    let reading = false;
    function schedule() {
      if (!active || !pending || reading || document.hidden || timer !== undefined) return;
      timer = window.setTimeout(async () => {
        timer = undefined;
        if (document.hidden || !active) return;
        const reload = historyChanged;
        historyChanged = false;
        pending = false;
        reading = true;
        const requestedAt = privacyRevision.current;
        try {
          const result = await memoryApi.status();
          if (!active) return;
          if (result.database.state === 'available' && requestedAt === privacyRevision.current) {
            setStorage({ kind: 'available', status: result });
          }
          if (reload) setLiveRevision(value => value + 1);
        } catch { /* The next notification or a fresh visit can retry. */ }
        finally { reading = false; schedule(); }
      }, 500);
    }
    void listen<boolean>('memory:changed', event => {
      historyChanged ||= event.payload === true;
      pending = true;
      schedule();
    }).then(remove => {
      if (active) unlisten = remove;
      else remove();
    }).catch(() => {});
    document.addEventListener('visibilitychange', schedule);
    return () => {
      active = false;
      window.clearTimeout(timer);
      unlisten?.();
      document.removeEventListener('visibilitychange', schedule);
    };
  }, []);

  function updatePreferences(settings: Preferences) {
    privacyRevision.current++;
    setStorage(current => current.kind === 'available' ? {
      ...current, status: {
        ...current.status, enabled: settings.enabled, paused: settings.paused,
        activeApplication: settings.enabled && !settings.paused ? current.status.activeApplication : null,
      },
    } : current);
    if (privacy === 'consent' && settings.enabled) window.requestAnimationFrame(() => privacyButton.current?.focus());
  }

  const available = storage.kind === 'available';
  const active = available ? storage.status.activeApplication : null;
  const stateLabel = storage.kind === 'web' ? 'Prévia no navegador' : storage.kind === 'loading'
    ? 'Preparando memória…' : storage.kind === 'unavailable' ? 'Armazenamento indisponível'
    : !storage.status.enabled ? 'Desativada' : storage.status.paused ? 'Pausada'
    : storage.status.collectionAvailable && !(storage.status.collectors ?? []).some(collector => collector.authorized)
      ? 'Sem fontes autorizadas' : 'Ativa';

  return <section className="module memory-module" aria-labelledby="memory-title">
    <header className="module-header memory-header">
      <div>
        <h1 id="memory-title">Memória</h1>
        <p className="memory-status" role="status">
          {available && <><span className="memory-status-dot" aria-hidden="true" /> Local · </>}
          {stateLabel}
        </p>
        {active && <p className="memory-live-app">
          Em utilização · {active.name} · {formatDuration(active.startedAtUtcMs, active.lastActivityAtUtcMs)}
        </p>}
      </div>
      <div className="module-tools">
        {available && <button ref={privacyButton} className="ui-button memory-quiet-action memory-privacy" type="button" onClick={() => setPrivacy('preferences')}>
          <Icon name="shield" /> Fontes e privacidade
        </button>}
      </div>
    </header>

    <MemoryExplorer revision={revision} onChange={() => setRevision(value => value + 1)}
      status={available ? storage.status : undefined} liveRevision={liveRevision} onNavigate={onNavigate}
      onEnable={available && !storage.status.enabled ? () => setPrivacy('consent') : undefined}
      unavailable={!available && (storage.kind === 'web' ? 'A consulta dos dados locais está disponível no aplicativo desktop.'
        : storage.kind === 'loading' ? 'Preparando o banco local…' : storage.error) || undefined}
      onRetry={storage.kind === 'unavailable' ? () => { setStorage({ kind: 'loading' }); setAttempt(value => value + 1); } : undefined} />

    {storage.kind === 'available' && privacy && <MemoryPreferences initialPanel={privacy}
      status={storage.status} onClose={() => setPrivacy(undefined)} onPreferences={updatePreferences}
      liveRevision={liveRevision} onStatus={status => {
        privacyRevision.current++;
        setStorage({ kind: 'available', status });
      }}
      onHistoryChange={() => setRevision(value => value + 1)} />}
  </section>;
}
