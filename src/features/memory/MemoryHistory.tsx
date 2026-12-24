import { Activity, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryDetails, MemoryRecord, recordCategoryLabel } from './MemoryRecord';
import { MemoryContexts } from './MemoryContexts';
import { MemoryCurve, MemoryTimeline } from './MemoryTimeline';
import { activityContexts, keepContextIds, type ActivityContext } from './contexts';
import { useSteadyScroll } from './steady';
import { formatTime, historyForDay } from './time';
import type { HistoryPage, HistoryRecord, MemoryFilter, MemoryView } from './types';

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

export function MemoryHistory({ day, days, filter, view, collectionAvailable, liveRevision, activeId, targetId, onEnable, moments, onMap, onRecord, onProject }: {
  day: Date; days: number; filter: MemoryFilter; view: MemoryView; collectionAvailable: boolean;
  liveRevision: number; activeId?: string; targetId?: string; onEnable?: () => void;
  moments?: boolean; onMap?: (record: HistoryRecord) => void;
  onRecord?: (record: HistoryRecord) => void; onProject?: (id: string) => void;
}) {
  const [page, setPage] = useState<HistoryPage>();
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const historyVersion = useRef(0);
  const loadedCount = useRef(0);
  const [detail, setDetail] = useState<HistoryRecord>();
  const [momentId, setMomentId] = useState<string>();
  const shownMoments = useRef<ActivityContext[]>([]);
  const groupedMoments = useMemo(() => moments && page
    ? keepContextIds(shownMoments.current, activityContexts(page.records, !page.nextCursor)).sort((a, b) => a.from - b.from) : [], [moments, page]);
  useEffect(() => { if (groupedMoments.length) shownMoments.current = groupedMoments; }, [groupedMoments]);
  const list = useRef<HTMLDivElement>(null);
  const hold = useSteadyScroll(list);
  const timestamp = day.getTime();

  useEffect(() => {
    let active = true;
    historyVersion.current++;
    async function reload() {
      const count = loadedCount.current;
      const date = new Date(timestamp);
      let result = await memoryApi.search(historyForDay(date, null, days), filter);
      let requestedPages = 1;
      const awaitingTarget = () => targetId && requestedPages < 10 &&
        !result.records.some(record => record.id === targetId);
      while (active && result.nextCursor && (result.records.length < count || awaitingTarget())) {
        const next = await memoryApi.search(historyForDay(date, result.nextCursor, days), filter);
        result = { records: [...result.records, ...next.records], nextCursor: next.nextCursor };
        requestedPages++;
      }
      return result;
    }
    void reload().then(result => {
      if (!active) return;
      loadedCount.current = result.records.length;
      hold();
      setPage(result);
      setError('');
    }).catch(failure => {
      if (active) setError(memoryErrorMessage(failure, 'Não foi possível consultar o histórico.'));
    });
    return () => { active = false; historyVersion.current++; };
  }, [timestamp, days, filter, attempt, liveRevision, targetId]);

  async function loadMore() {
    if (!page?.nextCursor || pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    const version = historyVersion.current;
    try {
      const next = await memoryApi.search(historyForDay(day, page.nextCursor, days), filter);
      if (version === historyVersion.current) {
        loadedCount.current = page.records.length + next.records.length;
        setPage({ records: [...page.records, ...next.records], nextCursor: next.nextCursor });
      }
    } catch (failure) {
      if (version === historyVersion.current) setError(memoryErrorMessage(failure, 'Não foi possível carregar mais registros.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  if (!page) return <MemoryStage view={view} title={error ? 'Histórico indisponível' : 'Carregando histórico'}>
    {!error && <p className="motion-loading">Consultando os registros locais…</p>}
    {error && <><p role="alert">{error}</p><button className="ui-button" type="button" onClick={() => {
      setError('');
      setAttempt(value => value + 1);
    }}>Tentar novamente</button></>}
  </MemoryStage>;

  if (page.records.length === 0) return <MemoryStage view={view} title={filter.term ? 'Nenhum resultado para a busca' : collectionAvailable
    ? 'Nenhum registro para esta consulta' : 'Sua história começa aqui'}>
    <p>{collectionAvailable ? 'Escolha outra data ou ajuste os filtros.'
      : 'Nenhum registro neste dia. Os coletores estão indisponíveis neste ambiente.'}</p>
    {onEnable && <button type="button" className="ui-button glass-surface memory-enable" onClick={onEnable}>Ativar memória</button>}
  </MemoryStage>;

  const selected = detail && page.records.find(record => record.id === detail.id && record.kind === detail.kind);
  const openRecord = onRecord ?? setDetail;
  const selectedMoment = groupedMoments.find(moment => moment.id === momentId);
  const items = moments ? groupedMoments.map(moment => ({
    key: moment.id,
    content: <button type="button" className="memory-record glass-surface memory-moment" aria-haspopup="dialog"
      onClick={() => setMomentId(moment.id)}>
      <span className="memory-record-icon"><Icon name={moment.projectId ? 'branch' : 'timeline'} /></span>
      <span className="memory-record-copy">
        <strong>{maskedText(moment.title)}</strong>
        <small>{moment.grouping === 'time' ? 'Agrupamento temporal' : moment.confidence === 'confirmed' ? 'Contexto confirmado' : moment.confidence === 'suggested'
          ? 'Agrupamento sugerido' : 'Registro original'}</small>
        <small>{formatTime(moment.from)} · {moment.entries.length} {moment.entries.length === 1 ? 'registro' : 'registros'}</small>
      </span>
    </button>,
  })) : page.records.map(record => ({
    key: record.kind + ':' + record.id,
    content: <MemoryRecord record={record} onOpen={openRecord} active={activeId === record.id} term={filter.term} />,
  }));
  const categories = new Map<string, HistoryRecord[]>();
  if (view === 'records') for (const record of page.records) {
    const label = recordCategoryLabel(record);
    const group = categories.get(label) ?? [];
    group.push(record);
    categories.set(label, group);
  }
  return <div className="memory-steady" ref={list}>
    {(view === 'contexts' || view === 'records') && <Activity mode={view === 'contexts' ? 'visible' : 'hidden'}>
      <MemoryContexts records={page.records} complete={!page.nextCursor} term={filter.term}
        activeId={activeId} targetId={targetId} onOpen={openRecord} onProject={onProject} inlineDetails={Boolean(onRecord)} />
    </Activity>}
    {view === 'records' && <div className="memory-results" aria-label="Resultados por categoria">
      <p role="status">{page.records.length} {page.records.length === 1 ? 'registro exibido' : 'registros exibidos'}
        {filter.term && <> para <strong>“{filter.term}”</strong></>}</p>
      {[...categories].map(([label, records]) => <section key={label}>
        <h3>{label}</h3>
        <ol className="memory-record-list">{records.map(record => <li key={record.kind + ':' + record.id} data-steady={record.kind + ':' + record.id}>
          <MemoryRecord record={record} onOpen={openRecord} active={record.id === activeId} term={filter.term} showDate inlineDetails={Boolean(onRecord)} />
        </li>)}</ol>
      </section>)}
    </div>}
    {(view === 'timeline' || view === 'list') && <>
      <Activity mode={view === 'timeline' ? 'visible' : 'hidden'}>
        <div className="memory-stage memory-stage-populated">
          <MemoryTimeline items={items} />
        </div>
      </Activity>
      <Activity mode={view === 'list' ? 'visible' : 'hidden'}>
        <div className="memory-stage memory-stage-populated">
          <ol className="memory-record-list" aria-label="Registros em ordem cronológica">
            {items.map(item => <li key={item.key} data-steady={item.key}>{item.content}</li>)}
          </ol>
        </div>
      </Activity>
    </>}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {(!collectionAvailable || page.nextCursor) && <div className="memory-history-tools">
      {!collectionAvailable && <p>A coleta automática está indisponível.</p>}
      {page.nextCursor && <button type="button" className="ui-button" disabled={busy}
        onClick={() => void loadMore()}>{busy ? 'Carregando…' : 'Carregar mais registros'}</button>}
      {view === 'contexts' && page.nextCursor && <p>Mais registros podem completar os contextos deste período.</p>}
    </div>}
    {selectedMoment && <Dialog title={<PrivateText value={selectedMoment.title} />} onCancel={() => setMomentId(undefined)}>
      {close => <>
        <p className="sync-dialog-description">{selectedMoment.grouping === 'time' ? 'Sessões próximas da mesma instalação.'
          : selectedMoment.confidence === 'confirmed' ? 'Contexto confirmado por evidências'
          : selectedMoment.confidence === 'suggested' ? 'Agrupamento sugerido' : 'Atividade registrada'}</p>
        <ol className="memory-record-list" aria-label="Registros originais">
          {selectedMoment.entries.map(({ record, suggested }) => <li key={record.kind + ':' + record.id}>
            {suggested && <small className="memory-suggested">Associação temporal sugerida</small>}
            <MemoryRecord record={record} onOpen={() => close(() => { setMomentId(undefined); setDetail(record); })}
              active={record.id === activeId} />
          </li>)}
        </ol>
        <div className="sync-dialog-actions"><DialogDismiss className="ui-button">Fechar</DialogDismiss></div>
      </>}
    </Dialog>}
    {selected && <MemoryDetails record={selected} active={activeId === selected.id} onClose={() => setDetail(undefined)}
      onMap={onMap && (record => { setDetail(undefined); onMap(record); })} />}
  </div>;
}
