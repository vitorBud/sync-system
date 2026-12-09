import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryHistory } from './MemoryHistory';
import { MemoryProjects } from './MemoryProjects';
import { MemoryRecovery } from './MemoryRecovery';
import { MemoryTimeNavigator } from './MemoryTimeNavigator';
import { formatDuration, historyForDay, localDay } from './time';
import type { HistoryRecord, MemoryFilter, MemorySummary, MemoryView, Project } from './types';

type View = 'contexts' | 'timeline' | 'summary';
const views: { id: View; label: string }[] = [
  { id: 'contexts', label: 'Contextos' },
  { id: 'timeline', label: 'Timeline' },
  { id: 'summary', label: 'Resumo' },
];

function savedChronology() {
  try { return localStorage.getItem('sync.memory.view') === 'list' ? 'list' : 'timeline'; }
  catch { return 'timeline'; }
}

export function MemoryExplorer({ collectionAvailable, liveRevision, revision, activeId, onEnable, onChange }: {
  collectionAvailable: boolean; liveRevision: number; revision: number; activeId?: string;
  onEnable?: () => void; onChange: () => void;
}) {
  const [view, setView] = useState<View>('contexts');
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
  const newestFirst = view === 'contexts';
  const showRecovery = newestFirst && !term && !category && !projectId && !targetId;
  const filter = useMemo(() => ({ term, category, projectId, newestFirst }), [term, category, projectId, newestFirst]);
  const historyView: MemoryView = view === 'timeline' ? details : view;

  useEffect(() => {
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
  }, [revision, liveRevision, projectRetry]);

  function submit(event: FormEvent) {
    event.preventDefault();
    setTargetId(undefined);
    setTerm(text.trim());
  }

  function showRecord(record: HistoryRecord) {
    setDay(localDay(new Date(record.startedAtUtcMs)));
    setDays(1);
    setText('');
    setTerm('');
    setCategory(null);
    setProjectId(null);
    setTargetId(record.id);
    setView('contexts');
  }

  function showProject(project: Project, kind?: 'file' | 'git') {
    if (project.lastActivityAtUtcMs) setDay(localDay(new Date(project.lastActivityAtUtcMs)));
    setDays(30);
    setText('');
    setTerm('');
    setCategory(kind ?? null);
    setProjectId(project.id);
    setTargetId(undefined);
    setView('contexts');
  }

  function selectChronology(mode: 'timeline' | 'list') {
    setDetails(mode);
    try { localStorage.setItem('sync.memory.view', mode); } catch { /* Keep the choice for the session. */ }
  }

  return <>
    <div className="memory-explorer-bar">
      <div className="segmented-control glass-surface memory-tabs" data-view={view} role="group" aria-label="Visualização da memória">
        {views.map(tab => <button key={tab.id} type="button" aria-pressed={view === tab.id} onClick={() => setView(tab.id)}>
          {tab.label}
        </button>)}
      </div>
      {!showRecovery && <button type="button" className="ui-button glass-surface" onClick={() => setManager({})}>
        Gerenciar projetos
      </button>}
      {view === 'timeline' && <div className="segmented-control glass-surface memory-switch"
        data-view={details} role="group" aria-label="Formato cronológico">
        <button type="button" aria-pressed={details === 'timeline'} onClick={() => selectChronology('timeline')}>Linha do tempo</button>
        <button type="button" aria-pressed={details === 'list'} onClick={() => selectChronology('list')}>Lista</button>
      </div>}
    </div>
    <form className="memory-query glass-surface" onSubmit={submit}>
      <label className="memory-search">
        <span>Pesquisar atividades</span>
        <input type="search" value={text} maxLength={120} placeholder="Arquivo, aplicativo, projeto ou commit"
          onChange={event => { setText(event.target.value); if (!event.target.value) setTerm(''); }} />
      </label>
      <button type="submit" className="ui-button">Pesquisar</button>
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
    </form>
    {projectsError && <div className="memory-action-row">
      <p className="control-feedback" role="alert">{projectsError}</p>
      <button type="button" className="ui-button" onClick={() => setProjectRetry(value => value + 1)}>Tentar novamente</button>
    </div>}
    {showRecovery && <MemoryRecovery revision={liveRevision + revision}
      onContext={showRecord} onProject={showProject} onGit={git => setManager({ git })} onManage={() => setManager({})} />}
    {view === 'summary'
      ? <Summary day={day} days={days} filter={filter} revision={liveRevision + revision} />
      : <MemoryHistory key={[day.getTime(), days, term, category, projectId, newestFirst, revision].join('|')}
        day={day} days={days} filter={filter} view={historyView} collectionAvailable={collectionAvailable}
        liveRevision={liveRevision} activeId={activeId} targetId={targetId} onEnable={onEnable} />}
    <MemoryTimeNavigator day={day} onChange={value => { setTargetId(undefined); setDay(value); }} />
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
    setResult(undefined);
    setError('');
    void memoryApi.summary(historyForDay(day, null, days), filter).then(value => { if (active) setResult(value); })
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
