import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Icon } from '../../components/layout/Icon';
import { native } from '../../platform/window';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryHistory, MemoryStage } from './MemoryHistory';
import { MemoryPreferences } from './MemoryPreferences';
import { MemoryTimeNavigator } from './MemoryTimeNavigator';
import { formatDuration, localDay } from './time';
import type { MemoryPreferences as Preferences, MemoryStatus, MemoryView } from './types';
import './memory.css';

type StorageState = { kind: 'web' } | { kind: 'loading' } | { kind: 'available'; status: MemoryStatus }
  | { kind: 'unavailable'; error: string };

const viewKey = 'sync.memory.view';

function readView(): MemoryView {
  try { return localStorage.getItem(viewKey) === 'list' ? 'list' : 'timeline'; }
  catch { return 'timeline'; }
}

export function Memory() {
  const [storage, setStorage] = useState<StorageState>({ kind: native ? 'loading' : 'web' });
  const [attempt, setAttempt] = useState(0);
  const [view, setView] = useState(readView);
  const [day, setDay] = useState(localDay);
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

  function selectView(next: MemoryView) {
    setView(next);
    try { localStorage.setItem(viewKey, next); } catch { /* Keep the choice for this session. */ }
  }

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
    ? 'Inicializando armazenamento…' : storage.kind === 'unavailable' ? 'Armazenamento indisponível'
    : !storage.status.enabled ? 'Desativada' : storage.status.paused ? 'Pausada' : 'Habilitada';

  return <section className="module memory-module" aria-labelledby="memory-title">
    <header className="module-header memory-header">
      <div>
        <h1 id="memory-title">Sua memória</h1>
        <p className="memory-status" role="status">
          {available && <><span className="memory-status-dot" aria-hidden="true" /> Banco local disponível · </>}
          {stateLabel}
          {storage.kind === 'available' && storage.status.collectionAvailable && storage.status.enabled &&
            !(storage.status.collectors ?? []).some(collector => collector.authorized) && ' · Nenhum coletor autorizado'}
        </p>
        {active && <p className="memory-live-app">
          Em utilização · {active.name} · {formatDuration(active.startedAtUtcMs, active.lastActivityAtUtcMs)}
        </p>}
      </div>
      <div className="module-tools">
        <div className="segmented-control glass-surface memory-switch" data-view={view}
          role="group" aria-label="Visualização da memória">
          <button type="button" aria-pressed={view === 'timeline'} onClick={() => selectView('timeline')}>
            <Icon name="timeline" /> Timeline
          </button>
          <button type="button" aria-pressed={view === 'list'} onClick={() => selectView('list')}>
            <Icon name="list" /> Lista
          </button>
        </div>
        {available && <button ref={privacyButton} className="ui-button glass-surface memory-privacy" type="button" onClick={() => setPrivacy('preferences')}>
          <Icon name="shield" /> Privacidade
        </button>}
      </div>
    </header>

    {storage.kind === 'available' ? <MemoryHistory key={day.getTime() + ':' + revision} day={day} view={view}
      collectionAvailable={storage.status.collectionAvailable} liveRevision={liveRevision}
      activeId={storage.status.activeApplication?.id} onEnable={!storage.status.enabled ? () => setPrivacy('consent') : undefined} />
      : <MemoryStage view={view} title={storage.kind === 'web' ? 'Sua história começa aqui'
        : storage.kind === 'loading' ? 'Abrindo sua memória' : 'Armazenamento indisponível'}>
        <p>{storage.kind === 'web' ? 'O armazenamento local da memória está disponível no aplicativo desktop.'
          : storage.kind === 'loading' ? 'Preparando o banco local.' : storage.error}</p>
        {storage.kind === 'unavailable' && <button className="ui-button" type="button" onClick={() => {
          setStorage({ kind: 'loading' });
          setAttempt(value => value + 1);
        }}>Tentar novamente</button>}
      </MemoryStage>}

    <MemoryTimeNavigator day={day} onChange={setDay} />
    {storage.kind === 'available' && privacy && <MemoryPreferences initialPanel={privacy}
      status={storage.status} onClose={() => setPrivacy(undefined)} onPreferences={updatePreferences}
      liveRevision={liveRevision} onStatus={status => {
        privacyRevision.current++;
        setStorage({ kind: 'available', status });
      }}
      onHistoryChange={() => setRevision(value => value + 1)} />}
  </section>;
}
