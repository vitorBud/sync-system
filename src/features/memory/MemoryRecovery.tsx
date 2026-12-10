import { useEffect, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { activityLabel } from './MemoryRecord';
import type { HistoryRecord, MemoryRecovery as Recovery, Project } from './types';

export function MemoryRecovery({ revision, onContext, onProject, onTimeline }: {
  revision: number; onContext: (record: HistoryRecord) => void;
  onProject: (project: Project) => void; onTimeline: () => void;
}) {
  const [data, setData] = useState<Recovery>();
  const [error, setError] = useState('');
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

  const [project, ...otherProjects] = data?.projects ?? [];
  const [file, ...otherFiles] = data?.files ?? [];
  const latest = data?.latest;
  const moreFiles = otherFiles.filter(record => record.id !== latest?.id);
  const apps = [...(data?.apps ?? [])].filter(record => record.id !== latest?.id)
    .sort((a, b) => b.startedAtUtcMs - a.startedAtUtcMs).slice(0, 3);
  const hasRecent = project || file || latest;
  const hasMore = otherProjects.length > 0 || moreFiles.length > 0 || apps.length > 0;

  function projectItem(item: Project) {
    return <button type="button" className="memory-resume-row memory-resume-activity memory-resume-project" key={item.id}
      onClick={() => onProject(item)}>
      <span className="memory-resume-icon"><Icon name="branch" /></span>
      <span className="memory-resume-copy">
        <small>Retomar projeto</small>
        <strong title={item.name}>{item.name}</strong>
      </span>
      <span className="memory-resume-arrow"><Icon name="chevron" /></span>
    </button>;
  }

  function fileItem(record: HistoryRecord) {
    const title = record.title ?? 'Arquivo modificado';
    return <button type="button" className="memory-resume-row memory-resume-activity" key={record.id} onClick={() => onContext(record)}>
      <span className="memory-resume-icon"><Icon name="file" /></span>
      <span className="memory-resume-copy">
        <small>Arquivo recente</small>
        <strong title={title}>{title}</strong>
      </span>
      <span className="memory-resume-arrow"><Icon name="chevron" /></span>
    </button>;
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
  </section>;
}
