import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { formatDateTime } from '../memory/time';
import { workspaceApi, workspaceError, type GitRoute, type GitView, type Space } from './api';
import { DialogError } from '../../components/feedback';
import { count, gitFacts, relationText } from './text';
import type { Perform } from './Workspace';

/** `revision` muda quando vale a pena ler o Git de novo. */
export function SpaceGit({ space, revision, nameOf, busy, perform }: {
  space: Space; revision: string; nameOf: (peer: string) => string; busy: boolean; perform: Perform;
}) {
  const [git, setGit] = useState<GitView | null>();
  const [error, setError] = useState('');
  const [route, setRoute] = useState<GitRoute & { push: boolean }>();
  const latest = useRef(0);
  const { id } = space;
  const load = useCallback(async () => {
    const turn = ++latest.current;
    try { const next = await workspaceApi.git(id); if (turn === latest.current) { setGit(next); setError(''); } }
    catch (cause) { if (turn === latest.current) setError(workspaceError(cause)); }
  }, [id]);
  useEffect(() => { void load(); return () => { latest.current++; }; }, [load, revision]);

  if (git === null || (!git && !error)) return null;
  const ask = (push: boolean) => perform(async () => setRoute({ ...await workspaceApi.gitRoute(id), push }));
  const unsent = git?.unsent ?? 0;

  return <section className="module-panel glass-surface" aria-labelledby="workspace-git-title">
    <h2 id="workspace-git-title">Git</h2>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {git && <>
      <ul className="workspace-facts" aria-label="Neste computador">
        <li><Icon name="branch" />{git.branch ? <PrivateText value={git.branch} /> : 'Fora de uma branch'}</li>
        {gitFacts(git).map(fact => <li key={fact}>{fact}</li>)}
      </ul>
      {unsent > 0 && <p className="workspace-warning"><Icon name="info" /><span>{unsent === 1 ? 'Existe 1 commit que só está neste computador.' : `Existem ${unsent.toLocaleString('pt-BR')} commits que só estão neste computador.`} Envie para continuar com o mesmo histórico em outro.</span></p>}
      {git.others.length > 0 && <ul className="workspace-rows">
        {git.others.map(other => <li key={other.peer}><div><strong>{nameOf(other.peer)}</strong>
          <p>{other.branch ? <PrivateText value={other.branch} /> : 'Fora de uma branch'}. {relationText(other)}
            {!!other.unsent && ` Tem ${count(other.unsent, 'commit', 'commits')} por enviar.`}
            {!!other.pending && ` Tem ${count(other.pending, 'alteração', 'alterações')} sem commit.`}</p>
          <small>Informado em {formatDateTime(other.receivedAtUtcMs)}</small></div></li>)}
      </ul>}
      {git.commits.length > 0 && <details className="workspace-more"><summary>Últimos commits daqui</summary>
        <ul className="workspace-commits">{git.commits.map(commit => <li key={commit.hash}><code>{commit.hash}</code><span>{commit.subject ? <PrivateText value={commit.subject} /> : 'Sem título'}</span></li>)}</ul>
      </details>}
      {git.branch && <div className="device-actions">
        <button type="button" className="ui-button" disabled={busy} onClick={() => void ask(false)}><Icon name="updates" />Buscar do servidor</button>
        {unsent > 0 && <button type="button" className="ui-button" disabled={busy} onClick={() => void ask(true)}><Icon name="send" />Enviar {count(unsent, 'commit', 'commits')}</button>}
      </div>}
    </>}
    {route && <Dialog title={route.push ? 'Enviar os commits?' : 'Buscar os commits?'} busy={busy} onCancel={() => setRoute(undefined)} className="workspace-dialog"
      description={route.push ? 'O Git envia os commits desta branch ao servidor. Quem tem acesso ao repositório pode vê-los.'
        : 'O Git traz a lista de commits do servidor. Seus arquivos e a sua branch não mudam.'}>
      {close => <>
        <dl className="workspace-route"><div><dt>Branch</dt><dd><PrivateText value={route.branch} /></dd></div>
          <div><dt>Servidor</dt><dd><SensitiveValue kind="endpoint" label="Servidor do Git" value={route.host} /></dd></div></dl>
        <DialogError />
        <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={async () => {
            if (!await perform(() => workspaceApi.gitRun(id, route.token, route.push), route.push ? 'O servidor aceitou os commits.' : 'Commits buscados. Seus arquivos não mudaram.')) return;
            void load();
            close(() => setRoute(undefined));
          }}>{busy ? (route.push ? 'Enviando…' : 'Buscando…') : route.push ? 'Enviar' : 'Buscar'}</button></div>
      </>}
    </Dialog>}
  </section>;
}
