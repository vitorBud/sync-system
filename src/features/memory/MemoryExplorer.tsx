import { Activity, useEffect, useLayoutEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { flushSync } from 'react-dom';
import { Icon, type IconName } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryHistory } from './MemoryHistory';
import { MemoryInsights } from './MemoryInsights';
import { MemoryIndexResults } from './MemoryIndexResults';
import { MemoryProjects } from './MemoryProjects';
import { MemoryRecovery } from './MemoryRecovery';
import { MemoryTimeNavigator } from './MemoryTimeNavigator';
import { SharedResults } from '../connect/SharedResults';
import { useConnect } from '../connect/useConnect';
import type { ShareCategory } from '../connect/api';
import { NeuralMap, type MapTarget } from './NeuralMap';
import type { MapCategory } from './neuralMapModel';
import { normalizeTerm } from './searchText';
import { localDay } from './time';
import type { HistoryRecord, MemoryFilter, MemoryStatus, Project } from './types';
import type { IndexEntity, IndexKind } from './indexTypes';

const views = [
  { id: 'overview', label: 'Visão Geral', icon: 'memory' },
  { id: 'timeline', label: 'Timeline', icon: 'timeline' },
  { id: 'insights', label: 'Insights', icon: 'list' },
] as const satisfies readonly { id: string; label: string; icon: IconName }[];
type View = typeof views[number]['id'];
type QueryView = 'timeline' | 'explore' | 'insights';
type Query = { day: Date; days: number; filter: MemoryFilter };
type IndexCategory = Extract<IndexKind, 'device' | 'games'> | 'project';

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

export function MemoryExplorer({ status, liveRevision, indexRevision, revision, historyPrivacyRevision, onEnable, onSources, onChange, onNavigate, unavailable, recovery, onRetry }: {
  status?: MemoryStatus; liveRevision: number; indexRevision: number; revision: number; historyPrivacyRevision: number;
  onEnable?: () => void; onSources: () => void; onChange: () => void; onNavigate: (page: 'devices' | 'games') => void;
  unavailable?: string; recovery?: ReactNode; onRetry?: () => void;
}) {
  const [view, setView] = useState<View>('overview');
  const [mapTarget, setMapTarget] = useState<MapTarget>();
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchRequest, setSearchRequest] = useState(0);
  const [indexCategory, setIndexCategory] = useState<IndexCategory>();
  const [origin, setOrigin] = useState('');
  const { status: connect } = useConnect();
  const hasPeers = Boolean(connect?.peers.length);
  const peerIndex = connect?.peers.findIndex(peer => peer.fingerprint === origin) ?? -1;
  const originPeer = connect?.peers[peerIndex];
  const source = origin === 'local' || originPeer ? origin : '';
  const showLocal = source === '' || source === 'local';
  const [chronology, setChronology] = useState<'timeline' | 'list'>(savedChronology);
  const [momentView, setMomentView] = useState(true);
  const [results, setResults] = useState<'records' | 'contexts'>('records');
  const [queries, setQueries] = useState<Record<QueryView, Query>>(() => ({
    timeline: emptyQuery(1), explore: emptyQuery(30), insights: emptyQuery(30),
  }));
  const [text, setText] = useState('');
  const [projectSnapshot, setProjectSnapshot] = useState<{ items: Project[]; privacyRevision: number }>();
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
  const projects = projectSnapshot?.privacyRevision === historyPrivacyRevision ? projectSnapshot.items : [];
  const historyRevision = historyPrivacyRevision + liveRevision;
  const exploreFilter = useMemo(() => ({ ...queries.explore.filter, newestFirst: true }), [queries.explore.filter]);
  const timelineFilter = useMemo(() => ({ ...queries.timeline.filter, includeOverlappingSessions: true }), [queries.timeline.filter]);

  useEffect(() => {
    const term = text.trim();
    if (!searchOpen || view !== 'overview' || results !== 'records' || term === queries.explore.filter.term) return;
    const timer = window.setTimeout(() => {
      setQueries(previous => ({ ...previous, explore: {
        ...previous.explore, filter: { ...previous.explore.filter, term },
      } }));
      setTargetId(undefined);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [queries.explore.filter.term, results, searchOpen, text, view]);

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
      setProjectSnapshot({ items: result, privacyRevision: historyPrivacyRevision });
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
  }, [ready, historyRevision, historyPrivacyRevision, projectRetry]);

  function go(next: View, reset = false, focus = false) {
    if (focus) nav.current?.querySelector<HTMLButtonElement>(`[data-memory-view="${next}"]`)?.focus({ preventScroll: true });
    const viewport = nav.current?.closest('.app-content');
    if (next === view) { if (reset) viewport?.scrollTo(0, 0); return; }
    flushSync(hideSensitiveValues);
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
    if (!searchOpen) {
      setIndexCategory(undefined);
      setOrigin('');
    }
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
    flushSync(hideSensitiveValues);
    focusResults.current = false;
    setSearchOpen(false);
    search.current?.focus();
  }

  function showRecord(record: HistoryRecord) {
    setIndexCategory(undefined);
    updateQuery('explore', () => ({ ...emptyQuery(1), day: localDay(new Date(record.startedAtUtcMs)) }));
    setText('');
    setTargetId(record.id);
    setResults('contexts');
    openResults();
  }

  function showProject(project: Project, kind?: 'file' | 'git') {
    setIndexCategory(undefined);
    const query = emptyQuery(30);
    if (project.lastActivityAtUtcMs) query.day = localDay(new Date(project.lastActivityAtUtcMs));
    updateQuery('explore', () => ({ ...query, filter: { ...query.filter, category: kind ?? null, projectId: project.id } }));
    setText('');
    setResults('contexts');
    openResults();
  }

  function exploreCategory(item: MapCategory, preset?: MemoryFilter['category']) {
    setIndexCategory(item === 'projects' ? 'project' : item === 'devices' ? 'device' : item === 'games' ? 'games' : undefined);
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
    go('overview', view !== 'overview');
  }

  function resumeProject(id: string) {
    const project = projects.find(project => project.id === id);
    if (project) showProjectOnMap(project);
    else setProjectRetry(value => value + 1);
  }

  /** Mesmo período do resumo, para que a lista confira com o número mostrado. */
  function showSessions(name: string) {
    setIndexCategory(undefined);
    setOrigin('');
    updateQuery('explore', () => ({ ...queries.insights, filter: { ...queries.insights.filter, category: 'app', term: name.slice(0, 120) } }));
    setText(name.slice(0, 120));
    setResults('records');
    openResults();
  }

  function exploreContexts() {
    if (!text.trim() && !searchOpen) {
      setIndexCategory(undefined);
      setOrigin('');
      updateQuery('explore', () => emptyQuery(30));
      setResults('contexts');
    }
    openResults();
  }

  function showIndexOnMap(entity: IndexEntity) {
    setMapTarget({ entity, origin: document.activeElement instanceof HTMLElement ? document.activeElement : undefined });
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
          <select value={(key === 'explore' ? indexCategory : undefined) ?? currentQuery.filter.category ?? ''} onChange={event => {
            const value = event.target.value;
            const source = value === 'device' || value === 'games' || value === 'project' ? value : undefined;
            if (key === 'explore') {
              setIndexCategory(source);
              if (source) setResults('records');
            }
            const category = (!source && value ? value : null) as MemoryFilter['category'];
            updateQuery(key, query => ({ ...query, filter: { ...query.filter, category } }));
          }}>
            <option value="">Todas</option><option value="app">Aplicativos</option><option value="file">Arquivos</option>
            <option value="download">Downloads</option><option value="git">Git</option>
            {key === 'explore' && <><option value="project">Projetos</option><option value="device">Dispositivo local</option>
              <option value="games">Jogos</option></>}
          </select>
        </label>
        {key === 'explore' && hasPeers && <div>
          <label>Origem <select value={originPeer ? String(peerIndex) : source} onChange={event => {
            const choice = event.target.value;
            setOrigin(choice === 'local' ? choice : choice === '' ? '' : connect?.peers[Number(choice)]?.fingerprint ?? '');
            setResults('records');
            updateQuery(key, query => ({ ...query, filter: { ...query.filter, projectId: null } }));
          }}>
            <option value="">Todos os dispositivos autorizados</option>
            <option value="local">Este computador</option>
            {connect?.peers.map((peer, index) => <option value={index} key={peer.fingerprint}>Connect {index + 1}</option>)}
          </select></label>
          {originPeer && <SensitiveValue kind="name" label="Nome da origem dos resultados" value={originPeer.name} />}
        </div>}
        {!(key === 'explore' && source && source !== 'local') && <label>Projeto
          <select value={projects.some(project => project.id === currentQuery.filter.projectId)
            ? String(projects.findIndex(project => project.id === currentQuery.filter.projectId)) : ''} onChange={event => {
            const projectId = event.target.value === '' ? null : projects[Number(event.target.value)]?.id ?? null;
            updateQuery(key, query => ({ ...query, filter: { ...query.filter, projectId } }));
          }}>
            <option value="">Todos</option>
            {projects.map((project, index) => <option value={index} key={project.id}>{maskedText(project.name)}</option>)}
          </select>
        </label>}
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
  const searchTerm = normalizeTerm(queries.explore.filter.term);
  const historyShare: Partial<Record<NonNullable<MemoryFilter['category']>, ShareCategory>> = {
    file: 'files', app: 'applications', git: 'git',
  };
  const sharedCategory: ShareCategory | null = indexCategory === 'project' ? 'projects' : indexCategory
    ?? (exploreFilter.category ? historyShare[exploreFilter.category] : null) ?? null;
  const matchingProjects = (indexCategory === 'project' || (!indexCategory && searchTerm &&
    (exploreFilter.category === null || exploreFilter.category === 'git'))) ? projects.filter(project => {
    if (exploreFilter.projectId && project.id !== exploreFilter.projectId) return false;
    const fields = [project.name, 'projeto', ...(project.gitEnabled ?
      [project.branch ?? '', project.headHash ?? '', 'git branch commit'] : [])];
    return searchTerm.split(/\s+/).every(part => normalizeTerm(fields.join(' ')).includes(part));
  }).sort((a, b) => Number(normalizeTerm(b.name).startsWith(searchTerm)) - Number(normalizeTerm(a.name).startsWith(searchTerm)) ||
    (b.lastActivityAtUtcMs ?? 0) - (a.lastActivityAtUtcMs ?? 0)) : [];
  const projectsFeedback = projectsError && <div className="memory-action-row">
    <p role="alert" className="control-feedback">{projectsError}</p>
    <button type="button" className="ui-button" onClick={() => setProjectRetry(value => value + 1)}>Tentar novamente</button>
  </div>;
  const searchPanel = status && <section className="memory-search-panel glass-surface" ref={resultPanel} tabIndex={-1}
    aria-labelledby="memory-search-results" onKeyDown={event => {
      if (event.key === 'Escape') { event.preventDefault(); closeResults(); }
    }}>
    <header>
      <h2 id="memory-search-results">{queries.explore.filter.term ? 'Resultados da busca' : 'Explorar a memória'}</h2>
      <button type="button" className="icon-button" aria-label="Fechar resultados" title="Fechar resultados" onClick={closeResults}>
        <Icon name="close" />
      </button>
    </header>
    <div className="memory-search-actions">
      <div className="segmented-control glass-surface memory-switch" data-view={results === 'contexts' ? 'list' : 'records'}
        role="group" aria-label="Agrupamento dos resultados">
        <button type="button" aria-pressed={results === 'records'} onClick={() => setResults('records')}>Registros</button>
        <button type="button" disabled={Boolean(indexCategory) || !showLocal} aria-pressed={results === 'contexts'} onClick={() => setResults('contexts')}>Contextos</button>
      </div>
      <button type="button" className="ui-button memory-quiet-action" onClick={() => setManager({})}>Gerenciar projetos</button>
    </div>
    <details className="memory-search-filters">
      <summary className="memory-quiet-action">Filtros e período <Icon name="chevron" /></summary>
      {queryControls('explore')}
      {projectsFeedback}
    </details>
    {hasPeers && (source === 'local' || originPeer || exploreFilter.projectId) && <p className="module-note">
      {originPeer ? `Origem selecionada · Connect ${peerIndex + 1}` : 'Origem selecionada · Este computador'}
    </p>}
    {showLocal && results === 'records' && (matchingProjects.length > 0 || indexCategory === 'project') && <section className="memory-results">
      <h3>Projetos autorizados</h3>
      {matchingProjects.length === 0 && <p>Nenhum projeto corresponde à pesquisa.</p>}
      <ul className="memory-record-list">{matchingProjects.map(project => <li key={project.id}>
        <button className="memory-record glass-surface" type="button" onClick={() => showProjectOnMap(project)}>
          <span className="memory-record-icon"><Icon name="branch" /></span>
          <span className="memory-record-copy"><strong>{maskedText(project.name)}</strong>
            <small>{project.branch ? `Git · ${maskedText(project.branch)}` : 'Projeto local'}</small></span>
        </button>
      </li>)}</ul>
    </section>}
    {showLocal && results === 'records' && indexCategory !== 'project' && <MemoryIndexResults
      key={queryKey(queries.explore) + ':' + revision + ':' + (indexCategory ?? '')}
      filter={queries.explore.filter} kind={indexCategory} revision={indexRevision} onOpen={showIndexOnMap} />}
    {hasPeers && source !== 'local' && results === 'records' && !exploreFilter.projectId && exploreFilter.category !== 'download' &&
      <SharedResults key={queryKey(queries.explore) + ':' + source + ':' + sharedCategory}
        fingerprint={source || null} term={queries.explore.filter.term} category={sharedCategory} />}
    {showLocal && !indexCategory && <MemoryHistory key={queryKey(queries.explore) + ':' + historyPrivacyRevision} {...queries.explore} filter={exploreFilter} view={results}
      collectionAvailable={status.collectionAvailable} liveRevision={historyRevision} activeId={activeId}
      targetId={targetId} onEnable={onEnable} onRecord={showOnMap} onProject={resumeProject} />}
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
          {ready ? 'O índice cobre fontes autorizadas. O filtro de período se aplica ao histórico.'
            : 'Pesquisa disponível com o banco local.'}
        </p>
      </div>
      {view === 'overview' && ready && <button type="button" className="ui-button memory-quiet-action memory-history-shortcut"
        onClick={exploreContexts}><Icon name="list" /> Ver contextos</button>}
    </div>
    {unavailable && <div className="memory-neural-notice" role="status">
      <p>{unavailable}</p>
      {onRetry && <button type="button" className="ui-button" onClick={onRetry}>Tentar novamente</button>}
      {recovery}
    </div>}
    <Activity mode={view === 'overview' ? 'visible' : 'hidden'}>
      <NeuralMap available={ready} revision={historyRevision} indexRevision={indexRevision} sourceRevision={revision} target={mapTarget}
        searchRequest={searchRequest} searchOpen={ready && searchOpen} searchPanel={searchPanel}
        onRecord={showRecord} onProject={showProject} activeId={activeId} onNavigate={onNavigate}
        onManage={() => setManager({})} onGit={git => setManager({ git })} onExplore={exploreCategory} />
      {status && <>
        {onEnable && <button type="button" className="ui-button memory-mind-open" onClick={onEnable}>Ativar memória</button>}
        <MemoryRecovery revision={historyRevision} privacyRevision={historyPrivacyRevision} onTimeline={() => go('timeline', false, true)}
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
        <MemoryHistory key={queryKey(queries.timeline) + ':' + historyPrivacyRevision} {...queries.timeline} filter={timelineFilter} view={chronology} moments={momentView}
          collectionAvailable={status.collectionAvailable} liveRevision={historyRevision} activeId={activeId} onEnable={onEnable} onMap={showOnMap} />
      </Activity>
      <Activity mode={view === 'insights' ? 'visible' : 'hidden'}>
        <MemoryInsights key={queryKey(queries.insights) + ':' + historyPrivacyRevision} {...queries.insights} revision={historyRevision + indexRevision}
          onProject={resumeProject} onApp={showSessions} onSources={onSources} />
      </Activity>
    </>}
    {manager && <MemoryProjects projects={projects} initialGit={manager.git} onClose={() => setManager(undefined)}
      onChange={onChange} onView={(project, kind) => { setManager(undefined); showProject(project, kind); }} />}
  </>;
}
