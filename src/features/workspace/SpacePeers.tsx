import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { formatDateTime } from '../memory/time';
import { workspaceApi, type Offer, type SharedLink, type Space, type WorkspacePeer } from './api';
import { DialogError } from '../../components/feedback';
import { directionOf, directions, linkText, type Direction } from './text';
import type { Perform } from './Workspace';

export function SpacePeers({ space, peers, offers, nameOf, busy, perform, onOpenDevices }: {
  space: Space; peers: readonly WorkspacePeer[]; offers: readonly Offer[]; nameOf: (peer: string) => string; busy: boolean;
  perform: Perform; onOpenDevices: () => void;
}) {
  const [choosing, setChoosing] = useState<{ peer: string; link?: SharedLink }>();
  const free = peers.filter(peer => !space.links.some(link => link.peer === peer.fingerprint));

  return <section className="module-panel glass-surface" aria-labelledby="workspace-peers-title">
    <h2 id="workspace-peers-title">Com quem você divide</h2>
    <p>Cada computador só escreve na própria pasta. O envio de um lado precisa do recebimento do outro.</p>
    {!peers.length && <div className="module-empty"><p>Nenhum computador pareado.</p>
      <button type="button" className="ui-button" onClick={onOpenDevices}><Icon name="devices" />Abrir Dispositivos</button></div>}
    <ul className="workspace-rows">
      {space.links.map(link => {
        const name = nameOf(link.peer);
        const { text, tone } = linkText(link, space, offers.find(offer => offer.peer === link.peer && offer.id === space.id));
        return <li key={link.peer}>
          <div><strong>{name}</strong><span className="workspace-direction">{directionOf(link).name}</span>
            <p className="workspace-state" data-tone={tone} role="status"><PrivateText value={text} /></p>
            {link.progress && link.progress.total > 0 && <progress className="transfer-progress" max={link.progress.bytes || 1} value={link.progress.doneBytes} aria-label={`Recebendo de ${name}`} />}
            {link.receives && link.atUtcMs !== null && <small>Última conferência em {formatDateTime(link.atUtcMs)}</small>}</div>
          <div className="workspace-row-actions">
            <button type="button" className="ui-button" disabled={busy} aria-label={`Mudar o que dividir com ${name}`} onClick={() => setChoosing({ peer: link.peer, link })}>Mudar</button>
            <button type="button" className="ui-button" disabled={busy} aria-label={`Parar de dividir com ${name}`}
              onClick={() => void perform(() => workspaceApi.unshare(space.id, link.peer), 'Você parou de dividir. O que já foi copiado continua lá.')}>Parar</button>
          </div>
        </li>;
      })}
      {free.map(peer => {
        const name = nameOf(peer.fingerprint);
        return <li key={peer.fingerprint}>
          <div><strong>{name}</strong>
            <small>{peer.supported === false ? 'Precisa de uma versão mais nova do SYNC' : peer.responding ? 'Não vê este projeto' : 'Não vê este projeto · Sem comunicação recente'}</small></div>
          <button type="button" className="ui-button" disabled={busy || peer.supported === false} aria-label={`Dividir com ${name}`}
            onClick={() => setChoosing({ peer: peer.fingerprint })}><Icon name="share" />Dividir</button>
        </li>;
      })}
    </ul>
    {choosing && <ShareDialog space={space} name={nameOf(choosing.peer)} current={choosing.link && directionOf(choosing.link).id} busy={busy}
      onClose={() => setChoosing(undefined)}
      onShare={(sends, receives) => perform(() => workspaceApi.share(space.id, choosing.peer, sends, receives),
        choosing.link ? 'Divisão alterada.' : 'Projeto dividido. No outro computador, abra Workspace e escolha a pasta.')} />}
  </section>;
}

function ShareDialog({ space, name, current, busy, onClose, onShare }: {
  space: Space; name: string; current?: Direction; busy: boolean; onClose: () => void; onShare: (sends: boolean, receives: boolean) => Promise<boolean>;
}) {
  const [direction, setDirection] = useState<Direction>(current ?? 'none');
  return <Dialog title={`Dividir ${maskedText(space.name)} com ${name}`} busy={busy} onCancel={onClose} className="workspace-dialog">
    {close => <form onSubmit={async event => {
      event.preventDefault();
      const { sends, receives } = directions.find(item => item.id === direction)!;
      if (await onShare(sends, receives)) close(onClose);
    }}>
      <fieldset className="drop-targets workspace-directions" disabled={busy}><legend>O que dividir</legend>
        {directions.map(item => <label key={item.id}>
          <input type="radio" name="direction" value={item.id} checked={direction === item.id} onChange={() => setDirection(item.id)} />
          <span><strong>{item.name}</strong><small>{item.help}</small></span></label>)}
      </fieldset>
      <p className="sync-dialog-description">Em todas as opções, ele vê a branch, as pendências, os nomes dos últimos arquivos, as páginas e a sua anotação.
        Chaves, senhas, .env e o histórico do Git nunca são enviados. A primeira cópia mostra uma prévia em quem recebe.</p>
      <DialogError />
      <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy}>{current ? 'Guardar' : 'Dividir'}</button></div>
    </form>}
  </Dialog>;
}
