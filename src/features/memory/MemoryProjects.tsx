import { useEffect, useState, type FormEvent } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { memoryApi, memoryErrorMessage } from './api';
import { formatDateTime } from './time';
import { partialReading, pendingWork } from './worktreeText';
import type { Project, ProjectGit, ProjectSettings } from './types';

export const gitStatus = (state: string) => ({
  folder: 'Pasta local',
  parentRepository: 'Subpasta de repositório · autorize a raiz para usar Git',
  repository: 'Repositório Git detectado',
  ready: 'Git disponível',
  detached: 'HEAD destacado',
  unborn: 'Repositório sem commits',
  gitUnavailable: 'Git indisponível neste computador',
  metadataUnavailable: 'Metadados Git inacessíveis ou fora do escopo',
  gitExecutionFailed: 'A consulta ao executável Git falhou',
  gitAccessDenied: 'O Git não confirmou o acesso ao repositório',
  gitReferenceInMotion: 'A referência mudou durante a consulta',
}[state] ?? state);

type Panel = { kind: 'list' } | { kind: 'edit' | 'git' | 'revoke'; project: Project };
type ProjectView = (project: Project, category?: 'file' | 'git') => void;

export function MemoryProjects({ projects, initialGit, onClose, onChange, onView }: {
  projects: Project[]; initialGit?: Project; onClose: () => void; onChange: () => void; onView: ProjectView;
}) {
  const [panel, setPanel] = useState<Panel>(initialGit ? { kind: 'git', project: initialGit } : { kind: 'list' });
  const [busy, setBusy] = useState(false);
  const [deleteGitHistory, setDeleteGitHistory] = useState(false);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean }>();

  async function perform(operation: () => Promise<void>) {
    setBusy(true);
    setFeedback(undefined);
    try { await operation(); }
    catch (error) { setFeedback({ text: memoryErrorMessage(error, 'Não foi possível concluir esta ação.'), error: true }); }
    finally { setBusy(false); }
  }

  function show(next: Panel) {
    setFeedback(undefined);
    setDeleteGitHistory(false);
    setPanel(next);
  }

  const title = panel.kind === 'list' ? 'Projetos autorizados' : panel.kind === 'edit' ?
    'Editar projeto' : panel.kind === 'git' ? 'Consulta Git' : 'Revogar autorização';
  return <Dialog title={title} busy={busy} onCancel={onClose} className="memory-project-dialog">
    {close => <>
      {panel.kind === 'list' && <>
        <p className="sync-dialog-description">
          Selecione uma pasta para associar seus registros a um projeto. A coleta de arquivos é configurada em Privacidade.
        </p>
        {projects.length > 0 ? <ul className="memory-project-list">
          {projects.map(project => <li key={project.id} className="memory-compact-panel glass-surface">
            <h3><PrivateText value={project.name} /></h3>
            <small className="memory-project-path"><SensitiveValue kind="path" label="Pasta do projeto" value={project.path} /></small>
            <p>{gitStatus(project.gitState)}{project.branch && <> · <PrivateText value={project.branch} /></>}</p>
            {project.lastActivityAtUtcMs && <p>Última atividade {formatDateTime(project.lastActivityAtUtcMs)}</p>}
            <div className="memory-action-row">
              <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async () => {
                await memoryApi.openProject(project.id, 'openFolder');
                setFeedback({ text: 'Pasta enviada ao explorador.' });
              })}>Abrir pasta</button>
              {project.editor && <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async () => {
                await memoryApi.openProject(project.id, 'openEditor');
                setFeedback({ text: 'Projeto enviado ao VS Code.' });
              })}>Abrir no editor</button>}
              <button type="button" className="ui-button" disabled={busy} onClick={() => close(() => onView(project, 'file'))}>Ver arquivos</button>
              {project.gitEnabled && <button type="button" className="ui-button" disabled={busy}
                onClick={() => show({ kind: 'git', project })}>Consultar Git</button>}
              <button type="button" className="ui-button" disabled={busy}
                onClick={() => show({ kind: 'edit', project })}>Editar</button>
            </div>
          </li>)}
        </ul> : <p>Nenhum projeto autorizado.</p>}
        <div className="sync-dialog-actions">
          <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async () => {
            const project = await memoryApi.chooseProject();
            if (project) {
              onChange();
              show({ kind: 'edit', project });
            }
          })}>{busy ? 'Aguarde…' : 'Selecionar pasta'}</button>
          <DialogDismiss className="ui-button" disabled={busy}>Fechar</DialogDismiss>
        </div>
      </>}
      {panel.kind === 'edit' && <ProjectForm key={panel.project.id} project={panel.project} busy={busy}
        onBack={() => show({ kind: 'list' })} onRevoke={() => show({ kind: 'revoke', project: panel.project })}
        onSave={settings => void perform(async () => {
          await memoryApi.saveProject(panel.project.id, settings);
          onChange();
          show({ kind: 'list' });
          setFeedback({ text: 'Projeto atualizado.' });
        })} />}
      {panel.kind === 'git' && <ProjectGitDetail key={panel.project.id} project={panel.project}
        onBack={() => show({ kind: 'list' })}
        onHistory={() => close(() => onView(panel.project, 'git'))} />}
      {panel.kind === 'revoke' && <>
        <p className="sync-dialog-description">Revogar o projeto <PrivateText value={panel.project.name} /> interrompe a coleta Git e remove os atalhos dele.</p>
        <label className="check-label"><input type="checkbox" checked={deleteGitHistory} disabled={busy}
          onChange={event => setDeleteGitHistory(event.target.checked)} />
          Apagar também os registros Git deste projeto da Memória
        </label>
        <div className="sync-dialog-actions">
          <button type="button" className="ui-button" disabled={busy}
            onClick={() => show({ kind: 'edit', project: panel.project })}>Voltar</button>
          <button type="button" className="ui-button danger-action" disabled={busy}
            onClick={() => void perform(async () => {
              await memoryApi.revokeProject(panel.project.id, deleteGitHistory);
              onChange();
              show({ kind: 'list' });
              setFeedback({ text: 'Autorização revogada.' });
            })}>{busy ? 'Revogando…' : 'Revogar projeto'}</button>
        </div>
      </>}
      {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
    </>}
  </Dialog>;
}

function ProjectForm({ project, busy, onSave, onBack, onRevoke }: {
  project: Project; busy: boolean; onSave: (settings: ProjectSettings) => void; onBack: () => void; onRevoke: () => void;
}) {
  const [name, setName] = useState(project.name);
  const [git, setGit] = useState(project.gitEnabled);
  const [messages, setMessages] = useState(project.gitMessages);
  const [editor, setEditor] = useState(project.editor);
  function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    onSave({ name, gitEnabled: git, gitAccepted: git, gitMessages: git && messages, gitConsentVersion: 1, editor });
  }
  return <form className="device-settings memory-project-form" onSubmit={save}>
    <p className="memory-project-path"><SensitiveValue kind="path" label="Pasta do projeto" value={project.path} /></p>
    <p>{gitStatus(project.gitState)}</p>
    <label>Nome do projeto
      <input required maxLength={80} value={name} disabled={busy} onChange={event => setName(event.target.value)} />
    </label>
    <label>Editor permitido
      <select value={editor ?? ''} disabled={busy} onChange={event => setEditor(event.target.value === 'vscode' ? 'vscode' : null)}>
        <option value="">Nenhum</option>
        <option value="vscode">Visual Studio Code</option>
      </select>
    </label>
    <fieldset disabled={busy || project.gitState === 'parentRepository'}>
      <legend>Permissões do Git</legend>
      <label className="check-label"><input type="checkbox" checked={git} onChange={event => setGit(event.target.checked)} />
        Autorizar leitura Git neste projeto
      </label>
      <p>A primeira leitura define o ponto de partida. Os commits que já existem ficam na consulta do repositório.</p>
      {git && <label className="check-label"><input type="checkbox" checked={messages} onChange={event => setMessages(event.target.checked)} />
        Incluir a primeira linha das mensagens de commit, que pode conter dados privados
      </label>}
    </fieldset>
    <div className="sync-dialog-actions">
      <button type="button" className="ui-button" disabled={busy} onClick={onRevoke}>Revogar autorização</button>
      <button type="button" className="ui-button" disabled={busy} onClick={onBack}>Voltar</button>
      <button type="submit" className="ui-button" disabled={busy}>{busy ? 'Salvando…' : 'Salvar projeto'}</button>
    </div>
  </form>;
}

function ProjectGitDetail({ project, onBack, onHistory }: { project: Project; onBack: () => void; onHistory: () => void }) {
  const [data, setData] = useState<ProjectGit>();
  const [error, setError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    let active = true;
    const query = attempt ? memoryApi.refreshProjectGit(project.id) : memoryApi.projectGit(project.id);
    void query.then(result => { if (active) setData(result); })
      .catch(cause => { if (active) setError(memoryErrorMessage(cause, 'Não foi possível consultar o Git.')); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [project.id, attempt]);
  return <>
    {!data && !error && <p className="motion-loading" role="status">Consultando repositório…</p>}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {data && <>
      <dl className="memory-details">
        <div><dt>Diagnóstico</dt><dd>{gitStatus(data.state)}</dd></div>
        <div><dt>Última consulta</dt><dd>{formatDateTime(data.checkedAtUtcMs)}</dd></div>
        {data.lastSuccessAtUtcMs != null && <div><dt>Última leitura bem-sucedida</dt>
          <dd>{formatDateTime(data.lastSuccessAtUtcMs)}</dd></div>}
        {data.branch && <div><dt>Branch</dt><dd><PrivateText value={data.branch} /></dd></div>}
        {data.commits[0] && <div><dt>Último commit da referência</dt><dd><code>{data.commits[0].hash.slice(0, 12)}</code>
          {' · '}{formatDateTime(data.commits[0].committedAtUtcMs)}</dd></div>}
      </dl>
      {data.worktree?.incomplete && <p role="note">{partialReading(data.worktree)}</p>}
      {data.worktree ? <dl className="memory-details">
        <div><dt>Preparados</dt><dd>{data.worktree.staged}</dd></div>
        <div><dt>Não preparados</dt><dd>{data.worktree.unstaged}</dd></div>
        <div><dt>Não rastreados</dt><dd>{data.worktree.untracked}</dd></div>
        <div><dt>Removidos</dt><dd>{data.worktree.removed}</dd></div>
        <div><dt>Renomeados no índice</dt><dd>{data.worktree.renamed}</dd></div>
        {data.worktree.conflicted > 0 && <div><dt>Conflitos</dt><dd>{data.worktree.conflicted}</dd></div>}
        <div><dt>Árvore de trabalho</dt><dd>{pendingWork({ ...data.worktree, ahead: 0 }) ? 'Alterações detectadas'
          : data.worktree.incomplete ? 'Nada detectado até aqui' : 'Sem alterações detectadas'}</dd></div>
        {data.worktree.ahead != null && data.worktree.behind != null && <div><dt>Upstream local</dt>
          <dd>{data.worktree.ahead} à frente · {data.worktree.behind} atrás</dd></div>}
      </dl> : data.stagedFiles !== null && <p>{data.stagedFiles} arquivos com alterações no índice do Git.</p>}
      {data.commits.length > 0 && <>
        <h3>Histórico do repositório</h3>
        <p>Consulta local dos commits da referência atual.</p>
        <ol className="memory-commit-list">
          {data.commits.map(commit => <li key={commit.hash}>
            <code>{commit.hash.slice(0, 12)}</code> <time>{formatDateTime(commit.committedAtUtcMs)}</time>
            {commit.subject && <p><PrivateText value={commit.subject} /></p>}
          </li>)}
        </ol>
      </>}
    </>}
    <div className="sync-dialog-actions">
      <button type="button" className="ui-button" onClick={onBack}>Voltar</button>
      <button type="button" className="ui-button" onClick={onHistory}>Ver atividades observadas</button>
      {(error || data) && <button type="button" className="ui-button" disabled={loading} onClick={() => {
        setError('');
        setLoading(true);
        setAttempt(value => value + 1);
      }}>{loading ? 'Consultando…' : 'Consultar novamente'}</button>}
    </div>
  </>;
}
