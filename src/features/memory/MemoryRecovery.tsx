import { useEffect, useRef, useState } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { activityLabel } from './MemoryRecord';
import { formatDateTime } from './time';
import { SharedResults } from '../connect/SharedResults';
import { useConnect } from '../connect/useConnect';
import { pendingSummary } from './worktreeText';
import type { HistoryRecord, MemoryRecovery as Recovery, Project } from './types';

export function MemoryRecovery({ revision, privacyRevision, onContext, onProject, onTimeline }: {
  revision: number; onContext: (record: HistoryRecord) => void;
  privacyRevision: number;
  onProject: (project: Project) => void; onTimeline: () => void;
}) {
  const { status: connect } = useConnect();
  const [result, setResult] = useState<{ data: Recovery; privacyRevision: number }>();
  const [error, setError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const section = useRef<HTMLElement>(null);
  const waiting = useRef<typeof result>(undefined);

  // Trocar a lista sob o cursor ou o foco levaria a pessoa a abrir outra coisa.
  function inUse() {
    return Boolean(section.current?.matches(':hover') || section.current?.contains(document.activeElement));
  }
  function release() {
    if (!waiting.current || inUse()) return;
    setResult(waiting.current);
    waiting.current = undefined;
  }

  useEffect(() => {
    let active = true;
    void memoryApi.recovery().then(result => {
      if (!active) return;
      const next = { data: result, privacyRevision };
      waiting.current = next;
      setResult(shown => shown?.privacyRevision === privacyRevision && inUse() ? shown : next);
      setError('');
    }).catch(cause => {
      if (active) setError(memoryErrorMessage(cause, 'Não foi possível recuperar as atividades recentes.'));
    });
    return () => { active = false; };
  }, [revision, privacyRevision, attempt]);

  const data = result?.privacyRevision === privacyRevision ? result.data : undefined;
  const resume = data?.resume;
  const [project, ...otherProjects] = data?.projects ?? [];
  const [file, ...otherFiles] = data?.files ?? [];
  const latest = data?.latest;
  const related = resume?.evidence ?? [];
  const moreFiles = otherFiles.filter(record => record.id !== latest?.id && !related.some(item => item.id === record.id));
  const apps = [...(data?.apps ?? [])].filter(record => record.id !== latest?.id)
    .sort((a, b) => b.startedAtUtcMs - a.startedAtUtcMs).slice(0, 3);
  const hasRecent = project || file || latest;
  const hasMore = otherProjects.length > 0 || moreFiles.length > 0 || apps.length > 0 || related.length > 0;

  function projectItem(item: Project) {
    const work = item.gitEnabled ? pendingSummary(item.worktree) : '';
    return <button type="button" className="memory-resume-row memory-resume-activity memory-resume-project" key={item.id}
      onClick={() => onProject(item)}>
      <span className="memory-resume-icon"><Icon name="branch" /></span>
      <span className="memory-resume-copy">
        <small>Retomar projeto</small>
        <strong>{maskedText(item.name)}</strong>
        {(work || item.id === resume?.projectId) && <small>
          {[item.id === resume?.projectId && item.branch && maskedText(item.branch), work || 'Este computador',
            !work && item.id === resume?.projectId && formatDateTime(resume.observedAtUtcMs)].filter(Boolean).join(' · ')}
        </small>}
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
        <strong>{maskedText(title)}</strong>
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
        <strong>{maskedText(title)}</strong>
      </span>
      <span className="memory-resume-arrow"><Icon name="chevron" /></span>
    </button>;
  }

  return <section className="memory-recovery neural-recovery" aria-labelledby="memory-recovery-title"
    ref={section} onPointerLeave={release} onBlur={() => window.setTimeout(release)}>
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
        {related.filter(record => record.id !== latest?.id && record.id !== file?.id)
          .map(record => record.category === 'file' ? fileItem(record) : activityItem(record))}
        {otherProjects.map(projectItem)}
        {moreFiles.map(fileItem)}
        {apps.map(record => activityItem(record))}
      </div>
    </details>}
    {!!connect?.peers.length && <SharedResults category="continuity" compact />}
    {error && <div><p className="control-feedback" role="alert">{error}</p>
      {!data && <button type="button" className="ui-button" onClick={() => setAttempt(value => value + 1)}>Tentar novamente</button>}
    </div>}
  </section>;
}
