import { Activity, useEffect, useLayoutEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import { Icon, type IconName } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryHistory } from './MemoryHistory';
import { MemoryInsights } from './MemoryInsights';
import { MemoryProjects } from './MemoryProjects';
import { MemoryRecovery } from './MemoryRecovery';
import { MemoryTimeNavigator } from './MemoryTimeNavigator';
import { NeuralMap, type MapTarget } from './NeuralMap';
import type { MapCategory } from './neuralMapModel';
import { localDay } from './time';
import type { HistoryRecord, MemoryFilter, MemoryStatus, Project } from './types';

const views = [
  { id: 'overview', label: 'Visão Geral', icon: 'memory' },
  { id: 'timeline', label: 'Timeline', icon: 'timeline' },
  { id: 'insights', label: 'Insights', icon: 'list' },
] as const satisfies readonly { id: string; label: string; icon: IconName }[];
type View = typeof views[number]['id'];
type QueryView = 'timeline' | 'explore' | 'insights';
type Query = { day: Date; days: number; filter: MemoryFilter };

function emptyQuery(days: number): Query {
  return { day: localDay(), days, filter: { term: '', category: null, projectId: null } };
}
function savedChronology() {
  try { return localStorage.getItem('sync.memory.view') === 'list' ? 'list' : 'timeline'; }
  catch { return 'timeline'; }
}
function queryKey(query: Query) {
  return JSON.stringify([query.day.getTime(), query.days, query.filter]);
}

export function MemoryExplorer({ status, liveRevision, revision, onEnable, onChange, onNavigate, unavailable, onRetry }: {
  status?: MemoryStatus; liveRevision: number; revision: number;
  onEnable?: () => void; onChange: () => void; onNavigate: (page: 'devices' | 'games') => void;
  unavailable?: string; onRetry?: () => void;
}) {
  const [view, setView] = useState<View>('overview');
  const [mapTarget, setMapTarget] = useState<MapTarget>();
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchRequest, setSearchRequest] = useState(0);
  const [chronology, setChronology] = useState<'timeline' | 'list'>(savedChronology);
  const [momentView, setMomentView] = useState(true);
  const [results, setResults] = useState<'records' | 'contexts'>('records');
  const [queries, setQueries] = useState<Record<QueryView, Query>>(() => ({
    timeline: emptyQuery(1), explore: emptyQuery(30), insights: emptyQuery(30),
  }));
  const [text, setText] = useState('');
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectsError, setProjectsError] = useState('');
  const [projectRetry, setProjectRetry] = useState(0);
  const [manager, setManager] = useState<{ git?: Project }>();
  const [targetId, setTargetId] = useState<string>();
  const nav = useRef<HTMLElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const resultPanel = useRef<HTMLElement>(null);
  const focusResults = useRef(false);
  const scroll = useRef<Partial<Record<View, number>>>({});
  const ready = Boolean(status);
  const historyRevision = revision + liveRevision;
  const exploreFilter = useMemo(() => ({ ...queries.explore.filter, newestFirst: true }), [queries.explore.filter]);

  useLayoutEffect(() => {
    const viewport = nav.current?.closest('.app-content');
    if (viewport) viewport.scrollTop = scroll.current[view] ?? 0;
  }, [view]);

  useEffect(() => {
    if (!focusResults.current || view !== 'overview' || !searchOpen) return;
    const frame = requestAnimationFrame(() => {
      const panel = resultPanel.current;
      if (!panel?.getClientRects().length) return;
      focusResults.current = false;
      panel.focus({ preventScroll: true });
      panel.scrollIntoView({ block: 'nearest' });
    });
    return () => cancelAnimationFrame(frame);
  }, [searchRequest, searchOpen, view]);

  useEffect(() => {
    function focusSearch(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing || !(event.metaKey || event.ctrlKey) || event.altKey ||
        event.key.toLowerCase() !== 'k' || search.current?.disabled || document.querySelector('dialog[open]')) return;
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
    }
    window.addEventListener('keydown', focusSearch);
    return () => window.removeEventListener('keydown', focusSearch);
  }, []);

  useEffect(() => {
    if (!ready) return;
    let current = true;
    void memoryApi.projects().then(result => {
      if (!current) return;
      setProjects(result);
      setProjectsError('');
      setQueries(previous => {
        let next = previous;
        for (const key of ['timeline', 'explore', 'insights'] as const) {
          const query = previous[key];
          if (query.filter.projectId && !result.some(project => project.id === query.filter.projectId)) {
            next = { ...next, [key]: { ...query, filter: { ...query.filter, projectId: null } } };
          }
        }
        return next;
      });
    }).catch(error => {
      if (current) setProjectsError(memoryErrorMessage(error, 'Não foi possível consultar os projetos.'));
    });
    return () => { current = false; };
  }, [ready, historyRevision, projectRetry]);

  function go(next: View, reset = false, focus = false) {
    if (focus) nav.current?.querySelector<HTMLButtonElement>(`[data-memory-view="${next}"]`)?.focus({ preventScroll: true });
    const viewport = nav.current?.closest('.app-content');
    if (next === view) { if (reset) viewport?.scrollTo(0, 0); return; }
    scroll.current[view] = viewport?.scrollTop ?? 0;
    if (reset) scroll.current[next] = 0;
    setView(next);
  }

  function updateQuery(view: QueryView, update: (query: Query) => Query) {
    setQueries(previous => ({ ...previous, [view]: update(previous[view]) }));
    if (view === 'explore') setTargetId(undefined);
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!ready) return;
    updateQuery('explore', previous => {
      const query = view === 'overview' && searchOpen ? previous : emptyQuery(30);
      return { ...query, filter: { ...query.filter, term: text.trim() } };
    });
    setResults('records');
    openResults();
  }

  function openResults() {
    focusResults.current = true;
    setSearchOpen(true);
    setSearchRequest(value => value + 1);
    go('overview', view !== 'overview');
  }

  function closeResults() {
    focusResults.current = false;
    setSearchOpen(false);
    search.current?.focus();
  }

  function showRecord(record: HistoryRecord) {
    updateQuery('explore', () => ({ ...emptyQuery(1), day: localDay(new Date(record.startedAtUtcMs)) }));
    setText('');
    setTargetId(record.id);
    setResults('contexts');
    openResults();
  }

  function showProject(project: Project, kind?: 'file' | 'git') {
    const query = emptyQuery(30);
    if (project.lastActivityAtUtcMs) query.day = localDay(new Date(project.lastActivityAtUtcMs));
    updateQuery('explore', () => ({ ...query, filter: { ...query.filter, category: kind ?? null, projectId: project.id } }));
    setText('');
    setResults('contexts');
    openResults();
  }

  function exploreCategory(item: MapCategory, preset?: MemoryFilter['category']) {
    updateQuery('explore', () => {
      const query = emptyQuery(30);
      return { ...query, filter: { ...query.filter, category: preset ?? (item === 'files' ? 'file' : item === 'apps' ? 'app' : null) } };
    });
    setText('');
    setResults(item === 'activity' ? 'contexts' : 'records');
    openResults();
  }

  function showOnMap(record: HistoryRecord) {
    setMapTarget({ record, origin: document.activeElement instanceof HTMLElement ? document.activeElement : undefined });
    go('overview', view !== 'overview');
  }

  function showProjectOnMap(project: Project) {
    setMapTarget({ project, origin: document.activeElement instanceof HTMLElement ? document.activeElement : undefined });
  }

  function selectChronology(value: 'timeline' | 'list') {
    setChronology(value);
    try { localStorage.setItem('sync.memory.view', value); } catch { /* Keep the current session selection. */ }
  }

  function queryControls(key: QueryView) {
    const currentQuery = queries[key];
    return <div className="memory-query-controls">
      <div className="memory-query">
        <label>Categoria
          <select value={currentQuery.filter.category ?? ''} onChange={event => {
            const category = (event.target.value || null) as MemoryFilter['category'];
            updateQuery(key, query => ({ ...query, filter: { ...query.filter, category } }));
          }}>
            <option value="">Todas</option><option value="app">Aplicativos</option><option value="file">Arquivos</option>
            <option value="download">Downloads</option><option value="git">Git</option>
          </select>
        </label>
        <label>Projeto
          <select value={currentQuery.filter.projectId ?? ''} onChange={event => {
            const projectId = event.target.value || null;
            updateQuery(key, query => ({ ...query, filter: { ...query.filter, projectId } }));
          }}>
            <option value="">Todos</option>
            {projects.map(project => <option value={project.id} key={project.id}>{project.name}</option>)}
          </select>
        </label>
        <label>Período
          <select value={currentQuery.days} onChange={event => {
            const days = Number(event.target.value);
            updateQuery(key, query => ({ ...query, days }));
          }}>
            <option value={1}>Dia selecionado</option><option value={30}>30 dias até a data</option>
          </select>
        </label>
        {key === 'explore' && currentQuery.filter.term && <button className="ui-button memory-quiet-action" type="button"
          onClick={() => { setText(''); updateQuery('explore', query => ({ ...query, filter: { ...query.filter, term: '' } })); search.current?.focus(); }}>
          <Icon name="close" /> Limpar busca
        </button>}
      </div>
      <MemoryTimeNavigator day={currentQuery.day} onChange={day => updateQuery(key, query => ({ ...query, day }))} />
    </div>;
  }

  const activeId = status?.activeApplication?.id;
  const projectsFeedback = projectsError && <div className="memory-action-row">
    <p role="alert" className="control-feedback">{projectsError}</p>
    <button type="button" className="ui-button" onClick={() => setProjectRetry(value => value + 1)}>Tentar novamente</button>
  </div>;
  const searchPanel = status && <section className="memory-search-panel glass-surface" ref={resultPanel} tabIndex={-1}
    aria-labelledby="memory-search-results" onKeyDown={event => {
      if (event.key === 'Escape') { event.preventDefault(); closeResults(); }
    }}>
    <header>
      <h2 id="memory-search-results">{queries.explore.filter.term ? 'Resultados da busca' : 'Histórico local'}</h2>
      <button type="button" className="icon-button" aria-label="Fechar resultados" title="Fechar resultados" onClick={closeResults}>
        <Icon name="close" />
      </button>
    </header>
    <div className="memory-search-actions">
      <div className="segmented-control glass-surface memory-switch" data-view={results === 'contexts' ? 'list' : 'records'}
        role="group" aria-label="Agrupamento dos resultados">
        <button type="button" aria-pressed={results === 'records'} onClick={() => setResults('records')}>Registros</button>
        <button type="button" aria-pressed={results === 'contexts'} onClick={() => setResults('contexts')}>Contextos</button>
      </div>
      <button type="button" className="ui-button memory-quiet-action" onClick={() => setManager({})}>Gerenciar projetos</button>
    </div>
    <details className="memory-search-filters">
      <summary className="memory-quiet-action">Filtros e período <Icon name="chevron" /></summary>
      {queryControls('explore')}
      {projectsFeedback}
    </details>
    <MemoryHistory key={queryKey(queries.explore)} {...queries.explore} filter={exploreFilter} view={results}
      collectionAvailable={status.collectionAvailable} liveRevision={historyRevision} activeId={activeId}
      targetId={targetId} onEnable={onEnable} onRecord={showOnMap} />
  </section>;
  return <>
    <nav className="memory-neural-nav" aria-label="Navegação da Memória" ref={nav}>
      <div className="segmented-control neural-tabs" data-view={view} onKeyDown={event => {
        const index = views.findIndex(item => item.id === (event.target as HTMLElement).closest('button')?.dataset.memoryView);
        if (index < 0) return;
        const last = views.length - 1;
        const targets = { ArrowLeft: (index + last) % views.length, ArrowRight: (index + 1) % views.length, Home: 0, End: last };
        const target = targets[event.key as keyof typeof targets];
        if (target === undefined) return;
        event.preventDefault();
        go(views[target].id, false, true);
      }}>
        {views.map(tab => <button key={tab.id} type="button" data-memory-view={tab.id} aria-pressed={view === tab.id}
          onClick={() => go(tab.id)}><Icon name={tab.icon} />{tab.label}</button>)}
      </div>
    </nav>
    <div className="memory-neural-stage" data-view={view}>
      <div className="memory-neural-copy">
        <form className="memory-spotlight glass-surface" onSubmit={submit} aria-label="Pesquisa na Memória" role="search">
          <Icon name="search" />
          <input ref={search} type="search" value={text} maxLength={120} placeholder="Buscar na memória"
            aria-label="Buscar na memória" aria-describedby="memory-search-scope" aria-keyshortcuts="Control+k Meta+k"
            disabled={!ready} onChange={event => {
              const next = event.target.value;
              setText(next);
              if (view === 'overview' && searchOpen && !next && queries.explore.filter.term) {
                updateQuery('explore', previous => ({ ...previous, filter: { ...previous.filter, term: '' } }));
              }
            }} />
          <button type="submit" className="ui-button" aria-label="Pesquisar" disabled={!ready}><span aria-hidden="true">↵</span></button>
        </form>
        <p className="memory-search-scope" id="memory-search-scope">
          {ready ? view === 'overview' && searchOpen ? 'Busca nas fontes locais autorizadas e no período selecionado.'
            : 'Busca nas fontes locais autorizadas dos últimos 30 dias.' : 'Pesquisa disponível com o banco local.'}
        </p>
      </div>
      {view === 'overview' && ready && <button type="button" className="ui-button memory-quiet-action memory-history-shortcut"
        onClick={openResults}><Icon name="list" /> Ver registros</button>}
    </div>
    {unavailable && <div className="memory-neural-notice" role="status">
      <p>{unavailable}</p>
      {onRetry && <button type="button" className="ui-button" onClick={onRetry}>Tentar novamente</button>}
    </div>}
    <Activity mode={view === 'overview' ? 'visible' : 'hidden'}>
      <NeuralMap available={ready} revision={historyRevision} sourceRevision={revision} target={mapTarget}
        searchRequest={searchRequest} searchOpen={ready && searchOpen} searchPanel={searchPanel}
        onRecord={showRecord} onProject={showProject} activeId={activeId} onNavigate={onNavigate}
        onManage={() => setManager({})} onGit={git => setManager({ git })} onExplore={exploreCategory} />
      {status && <>
        {onEnable && <button type="button" className="ui-button memory-mind-open" onClick={onEnable}>Ativar memória</button>}
        <MemoryRecovery revision={historyRevision} onTimeline={() => go('timeline', false, true)}
          onContext={showOnMap} onProject={showProjectOnMap} />
      </>}
    </Activity>
    {ready && view !== 'overview' && <section className="memory-query-section">
      <header className="memory-section-heading">
        <div>
          <h2>{view === 'timeline' ? 'Momentos digitais' : 'Resumo da memória'}</h2>
          <p>{view === 'timeline' ? 'Percorra o histórico na ordem em que aconteceu.' : 'Atividades registradas no período escolhido.'}</p>
        </div>
        {view === 'timeline' && <div className="memory-view-controls">
          <div className="segmented-control glass-surface memory-switch" data-view={momentView ? 'moments' : 'list'}
            role="group" aria-label="Conteúdo da Timeline">
            <button type="button" aria-pressed={momentView} onClick={() => setMomentView(true)}>Momentos</button>
            <button type="button" aria-pressed={!momentView} onClick={() => setMomentView(false)}>Atividades</button>
          </div>
          <div className="segmented-control glass-surface memory-switch" data-view={chronology} role="group" aria-label="Formato cronológico">
            <button type="button" aria-pressed={chronology === 'timeline'} onClick={() => selectChronology('timeline')}>Linha do tempo</button>
            <button type="button" aria-pressed={chronology === 'list'} onClick={() => selectChronology('list')}>Lista</button>
          </div>
        </div>}
      </header>
      {queryControls(view)}
      {projectsFeedback}
    </section>}
    {status && <>
      <Activity mode={view === 'timeline' ? 'visible' : 'hidden'}>
        <MemoryHistory key={queryKey(queries.timeline)} {...queries.timeline} view={chronology} moments={momentView}
          collectionAvailable={status.collectionAvailable} liveRevision={historyRevision} activeId={activeId} onEnable={onEnable} onMap={showOnMap} />
      </Activity>
      <Activity mode={view === 'insights' ? 'visible' : 'hidden'}>
        <MemoryInsights key={queryKey(queries.insights)} {...queries.insights} revision={historyRevision} />
      </Activity>
    </>}
    {manager && <MemoryProjects projects={projects} initialGit={manager.git} onClose={() => setManager(undefined)}
      onChange={onChange} onView={(project, kind) => { setManager(undefined); showProject(project, kind); }} />}
  </>;
}
