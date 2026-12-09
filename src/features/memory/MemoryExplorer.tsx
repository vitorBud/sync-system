import { Activity, useEffect, useLayoutEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import { Icon, type IconName } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryHistory } from './MemoryHistory';
import { MemoryProjects } from './MemoryProjects';
import { MemoryRecovery } from './MemoryRecovery';
import { MemoryTimeNavigator } from './MemoryTimeNavigator';
import { SyncMind } from './SyncMind';
import { formatDuration, historyForDay, localDay } from './time';
import type { HistoryRecord, MemoryFilter, MemoryStatus, MemorySummary, Project } from './types';

type View = 'overview' | 'timeline' | 'explore' | 'insights';
const views: { id: View; label: string }[] = [
  { id: 'overview', label: 'Visão Geral' },
  { id: 'timeline', label: 'Timeline' },
  { id: 'explore', label: 'Explorar' },
  { id: 'insights', label: 'Insights' },
];

const memoryCategories = [
  { id: 'files', label: 'Arquivos', icon: 'file', requiresHistory: true },
  { id: 'projects', label: 'Projetos', icon: 'branch', requiresHistory: true },
  { id: 'apps', label: 'Aplicativos', icon: 'devices', requiresHistory: true },
  { id: 'activity', label: 'Atividades', icon: 'timeline', requiresHistory: true },
  { id: 'devices', label: 'Dispositivos', icon: 'map', requiresHistory: false },
  { id: 'games', label: 'Jogos', icon: 'games', requiresHistory: false },
] as const satisfies readonly { id: string; label: string; icon: IconName; requiresHistory: boolean }[];

type MemoryCategory = typeof memoryCategories[number]['id'];

function savedChronology() {
  try { return localStorage.getItem('sync.memory.view') === 'list' ? 'list' : 'timeline'; }
  catch { return 'timeline'; }
}

export function MemoryExplorer({ status, liveRevision, revision, onEnable, onChange, onNavigate, unavailable, onRetry }: {
  status?: MemoryStatus; liveRevision: number; revision: number;
  onEnable?: () => void; onChange: () => void; onNavigate: (page: 'devices' | 'games') => void;
  unavailable?: string; onRetry?: () => void;
}) {
  const [view, setView] = useState<View>('overview');
  const [details, setDetails] = useState<'timeline' | 'list'>(savedChronology);
  const [day, setDay] = useState(localDay);
  const [days, setDays] = useState(1);
  const [text, setText] = useState('');
  const [term, setTerm] = useState('');
  const [category, setCategory] = useState<MemoryFilter['category']>(null);
  const [projectId, setProjectId] = useState<string | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectsError, setProjectsError] = useState('');
  const [projectRetry, setProjectRetry] = useState(0);
  const [manager, setManager] = useState<{ git?: Project }>();
  const [targetId, setTargetId] = useState<string>();
  const anchor = useRef<HTMLElement>(null);
  const categoryPicker = useRef<HTMLDetailsElement>(null);
  const scroll = useRef<Partial<Record<View, number>>>({});
  const ready = Boolean(status);
  const filter = useMemo(() => ({ term, category, projectId }), [term, category, projectId]);
  const recentFilter = useMemo(() => ({ ...filter, newestFirst: true }), [filter]);
  const queryKey = JSON.stringify([day.getTime(), days, term, category, projectId]);
  const activeId = status?.activeApplication?.id;

  useLayoutEffect(() => {
    const viewport = anchor.current?.closest('.app-content');
    if (viewport) viewport.scrollTop = scroll.current[view] ?? 0;
  }, [view]);

  function go(next: View, reset = false, focusNavigation = false) {
    if (focusNavigation) anchor.current?.querySelector<HTMLButtonElement>(`[data-memory-view="${next}"]`)?.focus({ preventScroll: true });
    if (next === view) {
      if (reset && anchor.current) anchor.current.closest('.app-content')?.scrollTo(0, 0);
      return;
    }
    scroll.current[view] = anchor.current?.closest('.app-content')?.scrollTop ?? 0;
    if (reset) scroll.current[next] = 0;
    setView(next);
  }

  useEffect(() => {
    if (!ready) return;
    let active = true;
    void memoryApi.projects().then(result => {
      if (!active) return;
      setProjects(result);
      setProjectsError('');
      setProjectId(current => current && result.some(project => project.id === current) ? current : null);
    }).catch(error => {
      if (active) setProjectsError(memoryErrorMessage(error, 'Não foi possível consultar os projetos.'));
    });
    return () => { active = false; };
  }, [ready, revision, liveRevision, projectRetry]);

  function submit(event: FormEvent) {
    event.preventDefault();
    setTargetId(undefined);
    setTerm(text.trim());
    if (view === 'overview') {
      setDays(30);
      setDay(localDay());
      setCategory(null);
      setProjectId(null);
    }
    go('explore', true);
  }

  function showRecord(record: HistoryRecord) {
    setDay(localDay(new Date(record.startedAtUtcMs)));
    setDays(1);
    setText('');
    setTerm('');
    setCategory(null);
    setProjectId(null);
    setTargetId(record.id);
    go('explore', true, true);
  }

  function showProject(project: Project, kind?: 'file' | 'git') {
    if (project.lastActivityAtUtcMs) setDay(localDay(new Date(project.lastActivityAtUtcMs)));
    setDays(30);
    setText('');
    setTerm('');
    setCategory(kind ?? null);
    setProjectId(project.id);
    setTargetId(undefined);
    go('explore', true, true);
  }

  function closeCategories() {
    const picker = categoryPicker.current;
    if (!picker?.open) return;
    picker.querySelector('summary')?.focus({ preventScroll: true });
    picker.open = false;
  }

  function openCategory(item: MemoryCategory) {
    closeCategories();
    if (item === 'devices' || item === 'games') { onNavigate(item); return; }
    if (!ready) return;
    if (item === 'projects') { setManager({}); return; }
    setText('');
    setTerm('');
    setTargetId(undefined);
    setProjectId(null);
    setCategory(item === 'files' ? 'file' : item === 'apps' ? 'app' : null);
    setDay(localDay());
    setDays(item === 'activity' ? 1 : 30);
    go(item === 'activity' ? 'timeline' : 'explore', true, true);
  }

  function selectChronology(mode: 'timeline' | 'list') {
    setDetails(mode);
    try { localStorage.setItem('sync.memory.view', mode); } catch { /* Keep the choice for the session. */ }
  }

  return <>
    <nav className="memory-neural-nav" aria-label="Navegação da Memória" ref={anchor}>
      <div className="segmented-control neural-tabs" data-view={view}
        onKeyDown={event => {
          const focused = (event.target as HTMLElement).closest('button')?.dataset.memoryView;
          const current = views.findIndex(item => item.id === (focused ?? view));
          const last = views.length - 1;
          const offsets = { ArrowLeft: (current + last) % views.length, ArrowRight: (current + 1) % views.length, Home: 0, End: last };
          const index = offsets[event.key as keyof typeof offsets];
          if (index === undefined) return;
          event.preventDefault();
          go(views[index].id);
          event.currentTarget.querySelectorAll('button')[index]?.focus({ preventScroll: true });
        }}>
        {views.map(tab => <button key={tab.id} type="button" data-memory-view={tab.id}
          aria-pressed={view === tab.id} onClick={() => go(tab.id)}>
          {tab.label}
        </button>)}
      </div>
    </nav>
    <div className="memory-neural-stage" data-view={view}>
      <Activity mode={view === 'overview' ? 'visible' : 'hidden'}>
        <SyncMind />
      </Activity>
      <div className="memory-neural-copy">
        {view === 'overview' && <div className="memory-neural-heading">
          <h2>Seu universo digital</h2>
        </div>}
        <form className="memory-spotlight glass-surface" onSubmit={submit} aria-label="Pesquisa no Memory">
          <Icon name="search" />
          <input type="search" value={text} maxLength={120} placeholder="O que você está procurando?"
            aria-label="O que você está procurando?" aria-describedby="memory-search-scope" disabled={!ready}
            onChange={event => { setText(event.target.value); if (!event.target.value) setTerm(''); }} />
          <button type="submit" className="ui-button" aria-label="Pesquisar" disabled={!ready}>
            <span aria-hidden="true">↵</span>
          </button>
        </form>
        <p className="memory-search-scope" id="memory-search-scope">
          {ready ? (view === 'overview' ? 'Arquivos, projetos e atividades dos últimos 30 dias'
            : (days === 30 ? 'Histórico local · 30 dias até a data escolhida' : 'Histórico local · dia selecionado'))
            : 'Pesquisa disponível com o banco local'}
        </p>
      </div>
      {view === 'overview' && <details className="memory-category-picker" ref={categoryPicker}
        onKeyDown={event => {
          if (event.key === 'Escape' && event.currentTarget.open) {
            event.preventDefault();
            closeCategories();
          }
        }}
        onToggle={event => {
          if (event.currentTarget.open) event.currentTarget.scrollIntoView({ block: 'nearest' });
        }}>
        <summary className="memory-quiet-action">Explorar por categoria <Icon name="chevron" /></summary>
        <div className="memory-category-options" role="group" aria-label="Categorias da Memória">
          {memoryCategories.map(item => <button key={item.id} type="button" className="ui-button memory-quiet-action"
            disabled={item.requiresHistory && !ready} onClick={() => openCategory(item.id)}>
            <Icon name={item.icon} />{item.label}
          </button>)}
        </div>
      </details>}
      {view === 'explore' && ready && <button type="button" className="ui-button glass-surface" onClick={() => setManager({})}>Gerenciar projetos</button>}
      {view === 'timeline' && <div className="segmented-control glass-surface memory-switch"
        data-view={details} role="group" aria-label="Formato cronológico">
        <button type="button" aria-pressed={details === 'timeline'} onClick={() => selectChronology('timeline')}>Linha do tempo</button>
        <button type="button" aria-pressed={details === 'list'} onClick={() => selectChronology('list')}>Lista</button>
      </div>}
    </div>
    {unavailable && <div className="memory-neural-notice" role="status">
      <p>{unavailable}</p>
      {onRetry && <button type="button" className="ui-button" onClick={onRetry}>Tentar novamente</button>}
    </div>}
    {ready && view !== 'overview' && <div className="memory-query glass-surface">
      <label>Categoria
        <select value={category ?? ''} onChange={event => { setTargetId(undefined); setCategory((event.target.value || null) as MemoryFilter['category']); }}>
          <option value="">Todas</option>
          <option value="app">Aplicativos</option>
          <option value="file">Arquivos</option>
          <option value="download">Downloads</option>
          <option value="git">Git</option>
        </select>
      </label>
      <label>Projeto
        <select value={projectId ?? ''} onChange={event => { setTargetId(undefined); setProjectId(event.target.value || null); }}>
          <option value="">Todos</option>
          {projects.map(project => <option value={project.id} key={project.id}>{project.name}</option>)}
        </select>
      </label>
      <label>Período
        <select value={days} onChange={event => { setTargetId(undefined); setDays(Number(event.target.value)); }}>
          <option value={1}>Dia selecionado</option>
          <option value={30}>30 dias até a data</option>
        </select>
      </label>
    </div>}
    {projectsError && <div className="memory-action-row">
      <p className="control-feedback" role="alert">{projectsError}</p>
      <button type="button" className="ui-button" onClick={() => setProjectRetry(value => value + 1)}>Tentar novamente</button>
    </div>}
    {status && <>
      <Activity mode={view === 'overview' ? 'visible' : 'hidden'}>
        {onEnable && <button type="button" className="ui-button memory-mind-open" onClick={onEnable}>Ativar memória</button>}
        <MemoryRecovery revision={liveRevision + revision} onTimeline={() => go('timeline', true, true)}
          onContext={showRecord} onProject={showProject} onGit={git => setManager({ git })} />
      </Activity>
      <Activity mode={view === 'timeline' ? 'visible' : 'hidden'}>
        <MemoryHistory key={queryKey} day={day} days={days} filter={filter} view={details}
          collectionAvailable={status.collectionAvailable} liveRevision={liveRevision + revision} activeId={activeId} onEnable={onEnable} />
      </Activity>
      <Activity mode={view === 'explore' ? 'visible' : 'hidden'}>
        <MemoryHistory key={queryKey} day={day} days={days} filter={recentFilter} view="contexts"
          collectionAvailable={status.collectionAvailable} liveRevision={liveRevision + revision}
          activeId={activeId} targetId={targetId} onEnable={onEnable} />
      </Activity>
      <Activity mode={view === 'insights' ? 'visible' : 'hidden'}>
        <Summary key={queryKey} day={day} days={days} filter={filter} revision={liveRevision + revision} />
      </Activity>
      {view !== 'overview' && <MemoryTimeNavigator day={day} onChange={value => { setTargetId(undefined); setDay(value); }} />}
    </>}
    {manager && <MemoryProjects projects={projects} initialGit={manager.git} onClose={() => setManager(undefined)}
      onChange={onChange} onView={(project, kind) => { setManager(undefined); showProject(project, kind); }} />}
  </>;
}

function Summary({ day, days, filter, revision }: { day: Date; days: number; filter: MemoryFilter; revision: number }) {
  const [result, setResult] = useState<MemorySummary>();
  const [error, setError] = useState('');
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    void memoryApi.summary(historyForDay(day, null, days), filter).then(value => {
      if (active) { setResult(value); setError(''); }
    })
      .catch(cause => { if (active) setError(memoryErrorMessage(cause, 'Não foi possível calcular o resumo.')); });
    return () => { active = false; };
  }, [day, days, filter, revision, attempt]);
  if (error) return <section className="ui-panel glass-surface">
    <p className="control-feedback" role="alert">{error}</p>
    <button type="button" className="ui-button" onClick={() => setAttempt(value => value + 1)}>Tentar novamente</button>
  </section>;
  if (!result) return <p className="motion-loading" role="status">Calculando resumo…</p>;
  return <section className="memory-summary ui-panel glass-surface" aria-labelledby="memory-summary-title">
    <h2 id="memory-summary-title">Resumo do período</h2>
    <dl className="memory-metrics">
      <div><dt>Registros</dt><dd>{result.records}</dd></div>
      <div><dt>Sessões</dt><dd>{result.sessions}</dd></div>
      <div><dt>Tempo registrado</dt><dd>{result.durationMs ? formatDuration(0, result.durationMs) : '0 min'}</dd></div>
      <div><dt>Arquivos com alterações</dt><dd>{result.files}</dd></div>
      <div><dt>Commits identificados</dt><dd>{result.commits}</dd></div>
    </dl>
    {result.records === 0 && <p>Nenhum registro corresponde a este período e filtros.</p>}
    <div className="memory-recovery-grid">
      {result.apps.length > 0 && <section>
        <h3>Aplicativos mais utilizados</h3>
        <ol className="memory-compact-list">{result.apps.map((entry, index) => <li key={entry.name + ':' + index}>
          <strong>{entry.name}</strong><small>{entry.count} sessões · {entry.durationMs ? formatDuration(0, entry.durationMs) : '0 min'}</small>
        </li>)}</ol>
      </section>}
      {result.projects.length > 0 && <section>
        <h3>Atividade por projeto</h3>
        <ol className="memory-compact-list">{result.projects.map((entry, index) => <li key={entry.name + ':' + index}>
          <strong>{entry.name}</strong><small>{entry.count} registros associados</small>
        </li>)}</ol>
      </section>}
    </div>
  </section>;
}
