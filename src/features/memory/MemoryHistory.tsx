import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryDetails, MemoryRecord } from './MemoryRecord';
import { MemoryCurve, MemoryTimeline } from './MemoryTimeline';
import { historyForDay } from './time';
import type { HistoryPage, HistoryRecord, MemoryView } from './types';

export function MemoryStage({ view, title, children }: { view: MemoryView; title: string; children: ReactNode }) {
  return <div className="memory-stage memory-stage-empty">
    {view === 'timeline' && <MemoryCurve />}
    <div className="memory-empty-copy">
      <div className="memory-empty-mark" aria-hidden="true"><Icon name="memory" /></div>
      <h2 role="status">{title}</h2>
      {children}
    </div>
  </div>;
}

export function MemoryHistory({ day, view, collectionAvailable, onEnable }: {
  day: Date; view: MemoryView; collectionAvailable: boolean; onEnable?: () => void;
}) {
  const [page, setPage] = useState<HistoryPage>();
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const [detail, setDetail] = useState<HistoryRecord>();
  const timestamp = day.getTime();

  useEffect(() => {
    let active = true;
    memoryApi.history(historyForDay(new Date(timestamp))).then(result => {
      if (active) setPage(result);
    }).catch(failure => {
      if (active) setError(memoryErrorMessage(failure, 'Não foi possível consultar o histórico.'));
    });
    return () => { active = false; };
  }, [timestamp, attempt]);

  async function loadMore() {
    if (!page?.nextCursor || pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      const next = await memoryApi.history(historyForDay(day, page.nextCursor));
      setPage({ records: [...page.records, ...next.records], nextCursor: next.nextCursor });
    } catch (failure) {
      setError(memoryErrorMessage(failure, 'Não foi possível carregar mais registros.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  if (!page) return <MemoryStage view={view} title={error ? 'Histórico indisponível' : 'Carregando histórico'}>
    {error && <><p role="alert">{error}</p><button className="ui-button" type="button" onClick={() => {
      setError('');
      setAttempt(value => value + 1);
    }}>Tentar novamente</button></>}
  </MemoryStage>;

  if (page.records.length === 0) return <MemoryStage view={view} title={collectionAvailable
    ? 'Nenhum registro neste dia' : 'Sua história começa aqui'}>
    <p>{collectionAvailable ? 'Escolha outra data para consultar o histórico.'
      : 'Nenhum registro neste dia. A coleta automática ainda está indisponível.'}</p>
    {onEnable && <button type="button" className="ui-button glass-surface memory-enable" onClick={onEnable}>Ativar memória</button>}
  </MemoryStage>;

  return <>
    <div className="memory-stage memory-stage-populated" key={view}>
      {view === 'timeline' ? <MemoryTimeline records={page.records} onOpen={setDetail} /> :
        <ol className="memory-record-list" aria-label="Registros em ordem cronológica">
          {page.records.map(record => <li key={record.kind + ':' + record.id}>
            <MemoryRecord record={record} onOpen={setDetail} />
          </li>)}
        </ol>}
    </div>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {(!collectionAvailable || page.nextCursor) && <div className="memory-history-tools">
      {!collectionAvailable && <p>A coleta automática está indisponível.</p>}
      {page.nextCursor && <button type="button" className="ui-button" disabled={busy}
        onClick={() => void loadMore()}>{busy ? 'Carregando…' : 'Carregar mais registros'}</button>}
    </div>}
    {detail && <MemoryDetails record={detail} onClose={() => setDetail(undefined)} />}
  </>;
}
