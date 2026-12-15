import { useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { native } from '../../platform/window';
import { formatDateTime } from '../memory/time';
import { readLocalSetup } from '../overview/LocalSetup';
import { connectApi, connectError, peerLabels, type FileRequest, type Pairing, type Peer } from './api';
import { useConnect } from './useConnect';
import { ShareDialog } from './ShareDialog';
import { TransferList } from './TransferList';

export function ConnectPanel({ focus }: { focus: boolean }) {
  const { status, error, refresh } = useConnect();
  const [name, setName] = useState(() => readLocalSetup()?.label ?? '');
  const [manual, setManual] = useState('');
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [review, setReview] = useState<Pairing>();
  const [remove, setRemove] = useState<Peer>();
  const [sharing, setSharing] = useState<Peer>();
  const [fileRequest, setFileRequest] = useState<FileRequest>();
  const heading = useRef<HTMLHeadingElement>(null);
  const pending = review && status?.pairings.find(pairing => pairing.id === review.id);
  useEffect(() => {
    if (focus) heading.current?.focus();
  }, [focus]);
  useEffect(() => {
    if (status?.localName) setName(status.localName);
  }, [status?.localName]);

  async function perform(operation: () => Promise<unknown>, onSuccess?: () => void) {
    setBusy(true);
    setFeedback('');
    try { await operation(); onSuccess?.(); refresh(); }
    catch (cause) { setFeedback(connectError(cause)); }
    finally { setBusy(false); }
  }

  if (!native) return null;
  return <section className="module-panel glass-surface" aria-labelledby="connect-panel-title">
    <div className="device-heading">
      <h2 id="connect-panel-title" tabIndex={-1} ref={heading}>SYNC Connect</h2>
      {status?.active && <span className="device-badge">Rede local</span>}
    </div>
    {error && <p className="control-feedback" role="alert">{error} <button className="ui-button" type="button" onClick={refresh}>Tentar novamente</button></p>}
    {!status && !error && <p className="motion-loading" role="status">Consultando o Connect…</p>}
    {status?.issue && <p className="control-feedback" role="status">{status.issue}</p>}
    {status && !status.active && <form onSubmit={event => {
      event.preventDefault();
      void perform(() => connectApi.enable(name.trim(), true));
    }}>
      <p>Ao ativar, o nome escolhido ficará visível para instalações do SYNC na mesma rede.</p>
      <label>Nome deste computador <input required maxLength={72} value={name} onChange={event => setName(event.target.value)} /></label>
      <div className="device-actions">
        <button className="ui-button ui-button-primary" disabled={busy || !name.trim()}>{busy ? 'Ativando…' : 'Ativar Connect'}</button>
        {status.enabled && <button className="ui-button" type="button" disabled={busy}
          onClick={() => void perform(() => connectApi.enable(name, false))}>Desativar Connect</button>}
      </div>
    </form>}
    {status?.active && <>
      <p>Este computador · <strong>{status.localName}</strong>{status.address && <> · <code>{status.address}</code></>}</p>
      {!status.discoveryAvailable && <p>A descoberta está indisponível. Você pode digitar um endereço local.</p>}
      <details>
        <summary>Parear por endereço</summary>
        <form onSubmit={event => {
          event.preventDefault();
          void perform(() => connectApi.pair(null, manual.trim()));
        }}>
          <label>Endereço e porta <input required maxLength={25} placeholder="192.168.1.20:45000" value={manual}
            onChange={event => setManual(event.target.value)} /></label>
          <button type="submit" className="ui-button" disabled={busy}>Solicitar pareamento</button>
        </form>
      </details>
      {status.nearby.length > 0 && <>
        <h3>Dispositivos próximos</h3>
        <ul className="memory-record-list">{status.nearby.map(device => <li key={device.fingerprint}>
          <div className="device-heading"><strong>{device.name}</strong>
            {device.compatible ? <button type="button" className="ui-button" disabled={busy}
              onClick={() => void perform(() => connectApi.pair(device.fingerprint, null))}>Parear</button>
              : <span>Versão incompatível</span>}
          </div>
        </li>)}</ul>
      </>}
      {status.pairings.length > 0 && <>
        <h3>Solicitações de pareamento</h3>
        <ul className="memory-record-list">{status.pairings.map(pairing => <li key={pairing.id}>
          <div className="device-heading"><strong>{pairing.name}</strong>
            {pairing.confirmed ? <span>Aguardando o outro computador</span> :
              <button type="button" className="ui-button" onClick={() => setReview(pairing)}>Comparar código</button>}
          </div>
        </li>)}</ul>
      </>}
      <div className="device-actions"><button className="ui-button" type="button" disabled={busy}
        onClick={() => void perform(() => connectApi.enable(status.localName, false))}>Desativar Connect</button></div>
    </>}
    {!!status?.peers.length && <>
      <h3>Dispositivos pareados</h3>
      <ul className="memory-record-list">{status.peers.map(peer => <li key={peer.fingerprint}>
        <div className="device-heading"><strong>{peer.name}</strong><span>{peerLabels[peer.state]}</span></div>
        {peer.lastSeenAtUtcMs !== null && <small>Última comunicação {formatDateTime(peer.lastSeenAtUtcMs)}</small>}
        <div className="device-actions">{peer.state === 'online' && <button className="ui-button" type="button" disabled={busy}
          onClick={() => void perform(async () => {
            const count = await connectApi.sendFiles(peer.fingerprint);
            if (count) setFeedback(count === 1 ? '1 arquivo enviado para aprovação.' : `${count} arquivos enviados para aprovação.`);
          })}>Enviar arquivos</button>}
          <button className="ui-button" type="button"
          onClick={() => setSharing(peer)}>Permissões de compartilhamento</button>
          <button className="ui-button" type="button"
          onClick={() => setRemove(peer)}>Remover pareamento</button></div>
      </li>)}</ul>
    </>}
    {!!status?.fileRequests.length && <>
      <h3>Solicitações de arquivos do Memory</h3>
      <ul className="memory-record-list">{status.fileRequests.map(request => <li key={request.id}>
        <div className="device-heading"><strong>{request.title}</strong><span>{request.peerName}</span></div>
        <button type="button" className="ui-button" disabled={busy} onClick={() => setFileRequest(request)}>Revisar solicitação</button>
      </li>)}</ul>
    </>}
    {status && <TransferList active={status.transfers} history={status.transferHistory} busy={busy} perform={perform} />}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    {fileRequest && <Dialog title="Autorizar envio de arquivo" onCancel={() => setFileRequest(undefined)} busy={busy}>
      {close => <>
        <p><strong>{fileRequest.peerName}</strong> pediu <strong>{fileRequest.title}</strong> pelo Memory.</p>
        <div className="sync-dialog-actions">
          {[false, true].map(approve => <button key={String(approve)} type="button" className={`ui-button${approve ? ' ui-button-primary' : ''}`}
            disabled={busy} onClick={() => void perform(async () => {
              const available = await connectApi.approveFileRequest(fileRequest.id, approve);
              if (!available) setFeedback('O arquivo mudou, ficou indisponível ou a solicitação expirou.');
            }, () => close(() => setFileRequest(undefined)))}>{approve ? 'Autorizar envio' : 'Recusar'}</button>)}
        </div>
      </>}
    </Dialog>}
    {sharing && <ShareDialog key={sharing.fingerprint} peer={sharing} dismiss={() => setSharing(undefined)} />}
    {review && <Dialog title="Confirmar pareamento" onCancel={() => setReview(undefined)} busy={busy}>
      {close => <>
        <p>{pending ? <>Confira este código também em <strong>{pending.name}</strong>.</> : 'Esta solicitação expirou ou foi encerrada.'}</p>
        {pending && <p><code aria-label="Código de verificação">{pending.code.slice(0, 4)} {pending.code.slice(4)}</code></p>}
        <div className="sync-dialog-actions">
          {pending ? <>
            <button className="ui-button" type="button" disabled={busy} onClick={() =>
              void perform(() => connectApi.decide(pending.id, null), () => close(() => setReview(undefined)))}>Recusar</button>
            <button className="ui-button ui-button-primary" type="button" disabled={busy} onClick={() =>
              void perform(() => connectApi.decide(pending.id, pending.code), () => close(() => setReview(undefined)))}>Os códigos conferem</button>
          </> : <DialogDismiss className="ui-button">Fechar</DialogDismiss>}
        </div>
      </>}
    </Dialog>}
    {remove && <Dialog title="Remover pareamento" onCancel={() => setRemove(undefined)} busy={busy}>
      {close => <>
        <p>Remover {remove.name} encerra o acesso deste dispositivo ao Connect local.</p>
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={() =>
            void perform(() => connectApi.revoke(remove.fingerprint), () => close(() => setRemove(undefined)))}>Remover</button>
        </div>
      </>}
    </Dialog>}
  </section>;
}
