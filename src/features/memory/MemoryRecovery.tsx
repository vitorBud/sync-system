import { useEffect, useState } from 'react';
import { memoryApi, memoryErrorMessage } from './api';
import { formatDateTime } from './time';
import type { HistoryRecord, MemoryRecovery as Recovery, Project } from './types';

export function MemoryRecovery({ revision, onContext, onProject, onGit, onManage }: {
  revision: number; onContext: (record: HistoryRecord) => void;
  onProject: (project: Project) => void; onGit: (project: Project) => void; onManage: () => void;
}) {
  const [data, setData] = useState<Recovery>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState<string>();
  const [feedback, setFeedback] = useState('');
  const [attempt, setAttempt] = useState(0);
  const [expanded, setExpanded] = useState(false);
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

  const projects = data?.projects.slice(0, expanded ? undefined : 1) ?? [];
  const files = data?.files.slice(0, expanded ? undefined : 2) ?? [];
  const apps = data?.apps.slice(0, expanded ? undefined : 2) ?? [];
  const hasMore = data && (data.projects.length > 1 || data.files.length > 2 || data.apps.length > 2);
  const latest = data?.latest;
  return <section className="memory-recovery ui-panel glass-surface" aria-labelledby="memory-recovery-title">
    <header className="memory-context-title">
      <h2 id="memory-recovery-title">Continuar de onde parei</h2>
      <button type="button" className="ui-button" onClick={onManage}>Gerenciar projetos</button>
    </header>
    {!data && !error && <p className="motion-loading" role="status">Consultando atividades recentes…</p>}
    {data && !data.latest && <p>As atividades registradas aparecem aqui assim que houver histórico.</p>}
    {latest && <p className="memory-recovery-latest">
      Última atividade <strong>{latest.title ?? latest.projectName ?? 'Atividade registrada'}</strong>
      <span>{formatDateTime(latest.startedAtUtcMs)}</span>
      <button type="button" className="ui-button" onClick={() => onContext(latest)}>Ver contexto</button>
    </p>}
    <div className="memory-recovery-grid">
      {projects.length > 0 && <section>
        <h3>Projetos recentes</h3>
        <ul className="memory-compact-list">
          {projects.map((project, index) => <li key={project.id}>
            <strong>{project.name}</strong>
            {index === 0 && <small>Último projeto com evidência</small>}
            <div className="memory-action-row">
              <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
                project.id, () => memoryApi.openProject(project.id, 'openFolder'), 'Pasta enviada ao explorador.',
              )}>Abrir pasta</button>
              {project.editor && <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
                project.id, () => memoryApi.openProject(project.id, 'openEditor'), 'Projeto enviado ao VS Code.',
              )}>Abrir no editor</button>}
              <button type="button" className="ui-button" onClick={() => onProject(project)}>Contexto</button>
              {project.gitEnabled && <button type="button" className="ui-button" onClick={() => onGit(project)}>Git</button>}
            </div>
          </li>)}
        </ul>
      </section>}
      {files.length > 0 && <section>
        <h3>Arquivos recentes</h3>
        <ul className="memory-compact-list">
          {files.map(record => <li key={record.id}>
            <strong>{record.title ?? 'Arquivo modificado'}</strong>
            {record.projectName && <small>{record.projectName}</small>}
            <div className="memory-action-row">
              <button type="button" className="ui-button" disabled={!!busy} onClick={() => void act(
                record.id, () => memoryApi.revealFile(record.id), 'Arquivo mostrado no explorador.',
              )}>{busy === record.id ? 'Abrindo…' : 'Mostrar arquivo'}</button>
              <button type="button" className="ui-button" onClick={() => onContext(record)}>Contexto</button>
            </div>
          </li>)}
        </ul>
      </section>}
      {apps.length > 0 && <section>
        <h3>Aplicativos recentes</h3>
        <ul className="memory-compact-list">
          {apps.map(record => <li key={record.id}>
            <strong>{record.title}</strong>
            <small>{formatDateTime(record.startedAtUtcMs)}</small>
          </li>)}
        </ul>
      </section>}
    </div>
    {hasMore && <div className="memory-action-row">
      <button type="button" className="ui-button" aria-expanded={expanded}
        onClick={() => setExpanded(value => !value)}>{expanded ? 'Recolher recentes' : 'Ver mais recentes'}</button>
    </div>}
    {error && <div><p className="control-feedback" role="alert">{error}</p>
      {!data && <button type="button" className="ui-button" onClick={() => setAttempt(value => value + 1)}>Tentar novamente</button>}
    </div>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
  </section>;
}
