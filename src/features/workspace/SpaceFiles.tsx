import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { workspaceApi, type Details, type Kept, type Space } from './api';
import { DialogError } from '../../components/feedback';
import { count, eventText, files, keptText, skips } from './text';
import type { Perform } from './Workspace';

export function SpaceFiles({ space, details, nameOf, busy, perform }: {
  space: Space; details?: Details; nameOf: (peer: string) => string; busy: boolean; perform: Perform;
}) {
  const [releasing, setReleasing] = useState<string>();
  const [forgetting, setForgetting] = useState<Kept>();
  const left = skips.filter(skip => space.skipped[skip.id]);
  const out = left.reduce((sum, skip) => sum + (space.skipped[skip.id] ?? 0), 0);
  const chosen = details?.folders.filter(folder => folder.included).length ?? 0;

  return <section className="module-panel glass-surface workspace-files" aria-labelledby="workspace-files-title">
    <h2 id="workspace-files-title">Arquivos</h2>
    {!details && <p className="motion-loading" role="status">Consultando…</p>}
    {details && <>
      <details><summary>Pastas que sincronizam <small>{details.folders.length ? `${chosen} de ${details.folders.length}` : 'Sem subpastas'}</small></summary>
        <p>Tirar uma pasta só para a troca dela. Os arquivos continuam nos dois computadores.</p>
        <ul className="workspace-folders">{details.folders.map(folder => <li key={folder.path}>
          <label className="check-label"><input type="checkbox" checked={folder.included} disabled={busy}
            onChange={() => void perform(() => workspaceApi.exclude(space.id, folder.path, folder.included), folder.included ? 'Pasta fora da sincronização.' : 'Pasta de volta à sincronização.')} />
            <span><PrivateText value={folder.path} /></span></label></li>)}</ul>
      </details>
      <details><summary>O que ficou de fora <small>{out ? count(out, 'item', 'itens') : 'Nada'}</small></summary>
        {left.map(skip => {
          const items = details.skipped.filter(item => item.reason === skip.id);
          const total = space.skipped[skip.id]!;
          return <div key={skip.id} className="workspace-skip"><h3>{skip.title} <small>{total.toLocaleString('pt-BR')}</small></h3><p>{skip.help}</p>
            <ul className="workspace-names">{items.slice(0, 20).map(item => <li key={item.path}><PrivateText value={item.path} />
              {skip.id === 'suspect' && <button type="button" className="ui-button" disabled={busy} aria-label={`Liberar ${maskedText(item.path)}`} onClick={() => setReleasing(item.path)}>Liberar</button>}</li>)}</ul>
            {total > Math.min(items.length, 20) && <small>E mais {(total - Math.min(items.length, 20)).toLocaleString('pt-BR')}.</small>}</div>;
        })}
        {details.allowed.length > 0 && <div className="workspace-skip"><h3>Liberados por você</h3>
          <ul className="workspace-names">{details.allowed.map(path => <li key={path}><PrivateText value={path} />
            <button type="button" className="ui-button" disabled={busy} aria-label={`Bloquear ${maskedText(path)}`}
              onClick={() => void perform(() => workspaceApi.allow(space.id, path, false), 'Arquivo bloqueado de novo. A cópia que já saiu continua no outro computador.')}>Bloquear</button></li>)}</ul></div>}
      </details>
      <details><summary>Área recuperável <small>{space.kept ? `${files(space.kept)} · ${formatSize(space.keptBytes)}` : 'Vazia'}</small></summary>
        <p>O que saiu ou foi trocado por uma versão de outro computador fica aqui por 30 dias, dentro da própria pasta do projeto.</p>
        <ul className="workspace-rows">{details.kept.map(item => <li key={item.id}>
          <div><strong><PrivateText value={item.path} /></strong>
            <small>{keptText[item.reason]}{item.peer && ` · ${nameOf(item.peer)}`} · {formatSize(item.size)} · {formatDateTime(item.atUtcMs)}</small></div>
          <div className="workspace-row-actions">
            <button type="button" className="ui-button" disabled={busy} aria-label={`Recuperar ${maskedText(item.path)}`}
              onClick={() => void perform(() => workspaceApi.restore(item.id), 'Arquivo recuperado. Se o lugar estava ocupado, ele voltou com outro nome.')}>Recuperar</button>
            <button type="button" className="icon-button" disabled={busy} aria-label={`Apagar de vez ${maskedText(item.path)}`} title="Apagar de vez" onClick={() => setForgetting(item)}><Icon name="remove" /></button></div>
        </li>)}</ul>
      </details>
      <details><summary>Histórico <small>{details.history.length ? count(details.history.length, 'registro', 'registros') : 'Vazio'}</small></summary>
        <ul className="workspace-history">{details.history.map((event, index) => <li key={`${event.atUtcMs}-${index}`}>
          <time dateTime={new Date(event.atUtcMs).toISOString()}>{formatDateTime(event.atUtcMs)}</time>
          <span>{eventText(event.kind)}{event.path && <>: <PrivateText value={event.path} /></>}{event.peer && <small> · {nameOf(event.peer)}</small>}</span></li>)}</ul>
      </details>
    </>}

    {releasing && <Dialog title="Liberar este arquivo?" busy={busy} onCancel={() => setReleasing(undefined)} className="workspace-dialog"
      description="Ele parece ter uma chave, uma senha ou um token. Se liberar, o arquivo inteiro vai para os computadores que recebem este projeto. Abra e confira antes.">
      {close => <><p><PrivateText value={releasing} /></p><DialogError />
        <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={async () => {
            if (await perform(() => workspaceApi.allow(space.id, releasing, true), 'Arquivo liberado.')) close(() => setReleasing(undefined));
          }}>Conferi, pode liberar</button></div></>}
    </Dialog>}
    {forgetting && <Dialog title="Apagar esta cópia de vez?" busy={busy} onCancel={() => setForgetting(undefined)} className="workspace-dialog"
      description="Ela sai da área recuperável e não vai para a Lixeira. O arquivo atual do projeto não muda.">
      {close => <><p><PrivateText value={forgetting.path} /></p><DialogError />
        <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={async () => {
            if (await perform(() => workspaceApi.forgetKept(forgetting.id), 'Cópia apagada.')) close(() => setForgetting(undefined));
          }}>Apagar de vez</button></div></>}
    </Dialog>}
  </section>;
}
