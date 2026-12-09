import { useEffect, useState, type ToggleEvent } from 'react';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { activityLabel } from './MemoryRecord';
import { formatDateTime } from './time';
import type { HistoryRecord, MemoryRecovery as Recovery, Project } from './types';

function showOpenedDetails(event: ToggleEvent<HTMLDetailsElement>) {
  if (event.currentTarget.open) event.currentTarget.scrollIntoView({ block: 'nearest' });
}

export function MemoryRecovery({ revision, onContext, onProject, onGit, onTimeline }: {
  revision: number; onContext: (record: HistoryRecord) => void;
  onProject: (project: Project) => void; onGit: (project: Project) => void; onTimeline: () => void;
}) {
  const [data, setData] = useState<Recovery>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState<string>();
  const [feedback, setFeedback] = useState('');
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    void memoryApi.recovery().then(result => {
      if (active) { setData(result); setError(''); }
    }).catch(cause => {
      if (active) setError(memoryErrorMessage(cause, 'Não foi possível recuperar as atividades recentes.'));
    });
    return () => { active = false; };
  }, [revision, attempt]);

  async function act(id: string, operation: () => Promise<void>, done: string) {
    setBusy(id);
    setFeedback('');
    setError('');
    try {
      await operation();
      setFeedback(done);
    } catch (cause) {
      setError(memoryErrorMessage(cause, 'Não foi possível abrir o item.'));
    } finally {
      setBusy(undefined);
    }
  }

  const [project, ...otherProjects] = data?.projects ?? [];
  const [file, ...otherFiles] = data?.files ?? [];
  const latest = data?.latest;
  const moreFiles = otherFiles.filter(record => record.id !== latest?.id);
  const apps = [...(data?.apps ?? [])].filter(record => record.id !== latest?.id)
    .sort((a, b) => b.startedAtUtcMs - a.startedAtUtcMs).slice(0, 3);
  const hasRecent = project || file || latest;
  const hasMore = otherProjects.length > 0 || moreFiles.length > 0 || apps.length > 0;

  function projectItem(item: Project) {
    const context = [
      item.lastActivityAtUtcMs !== null && formatDateTime(item.lastActivityAtUtcMs),
      item.gitEnabled && item.branch,
      item.gitEnabled && item.stagedFiles !== null && item.stagedFiles + ' no índice Git',
    ].filter(Boolean).join(' · ');
    return <details className="memory-resume-item" name="memory-recents" key={item.id} onToggle={showOpenedDetails}>
      <summary className="memory-resume-row">
        <span className="memory-resume-icon"><Icon name="branch" /></span>
        <span className="memory-resume-copy">
          <small>Projeto recente</small>
          <strong title={item.name}>{item.name}</strong>
        </span>
        <span className="memory-resume-arrow"><Icon name="chevron" /></span>
      </summary>
      <div className="memory-resume-context">
        {context && <p>{context}</p>}
        <div className="memory-action-row">
          {item.editor && <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
            item.id, () => memoryApi.openProject(item.id, 'openEditor'), 'Projeto enviado ao VS Code.',
          )}>Abrir no editor</button>}
          <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
            item.id, () => memoryApi.openProject(item.id, 'openFolder'), 'Pasta enviada ao explorador.',
          )}>Abrir pasta</button>
          <button type="button" className="ui-button" onClick={() => onProject(item)}>Ver contexto</button>
          {item.gitEnabled && <button type="button" className="ui-button" onClick={() => onGit(item)}>Ver Git</button>}
        </div>
      </div>
    </details>;
  }

  function fileItem(record: HistoryRecord) {
    const title = record.title ?? 'Arquivo modificado';
    return <details className="memory-resume-item" name="memory-recents" key={record.id} onToggle={showOpenedDetails}>
      <summary className="memory-resume-row">
        <span className="memory-resume-icon"><Icon name="file" /></span>
        <span className="memory-resume-copy">
          <small>Arquivo recente</small>
          <strong title={title}>{title}</strong>
        </span>
        <span className="memory-resume-arrow"><Icon name="chevron" /></span>
      </summary>
      <div className="memory-resume-context">
        <p>{[record.projectName, formatDateTime(record.startedAtUtcMs)].filter(Boolean).join(' · ')}</p>
        <div className="memory-action-row">
          <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
            record.id, () => memoryApi.revealFile(record.id), 'Arquivo mostrado no explorador.',
          )}>{busy === record.id ? 'Abrindo…' : 'Mostrar arquivo'}</button>
          <button type="button" className="ui-button" onClick={() => onContext(record)}>Ver contexto</button>
        </div>
      </div>
    </details>;
  }

  function activityItem(record: HistoryRecord, mostRecent = false) {
    const activity = activityLabel(record);
    const title = record.category === 'git' ? activity : record.title ?? record.projectName ?? activity;
    return <button type="button" className="memory-resume-row memory-resume-activity" key={record.id}
      onClick={() => onContext(record)}>
      <span className="memory-resume-icon"><Icon name="timeline" /></span>
      <span className="memory-resume-copy">
        <small>{mostRecent ? 'Última atividade' : activity}</small>
        <strong title={title}>{title}</strong>
      </span>
      <span className="memory-resume-arrow"><Icon name="chevron" /></span>
    </button>;
  }

  return <section className="memory-recovery neural-recovery" aria-labelledby="memory-recovery-title">
    <header className="memory-context-title">
      <h2 id="memory-recovery-title">Continue de onde parou</h2>
      <button type="button" className="ui-button memory-quiet-action memory-timeline-link" onClick={onTimeline}>
        Ver Timeline <Icon name="chevron" />
      </button>
    </header>
    {!data && !error && <p className="motion-loading" role="status">Consultando atividades recentes…</p>}
    {data && !hasRecent && !hasMore && <p>Suas atividades recentes aparecem aqui quando houver histórico.</p>}
    {hasRecent && <div className="memory-resume-items">
      {project && projectItem(project)}
      {file && fileItem(file)}
      {latest && latest.id !== file?.id && activityItem(latest, true)}
    </div>}
    {hasMore && <details className="memory-resume-more">
      <summary className="memory-quiet-action">Mais recentes <Icon name="chevron" /></summary>
      <div className="memory-resume-items">
        {otherProjects.map(projectItem)}
        {moreFiles.map(fileItem)}
        {apps.map(record => activityItem(record))}
      </div>
    </details>}
    {error && <div><p className="control-feedback" role="alert">{error}</p>
      {!data && <button type="button" className="ui-button" onClick={() => setAttempt(value => value + 1)}>Tentar novamente</button>}
    </div>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
  </section>;
}
