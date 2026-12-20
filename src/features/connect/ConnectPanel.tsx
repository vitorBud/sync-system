import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { routeLabel } from '../../core/connectivity';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { native } from '../../platform/window';
import { formatDateTime } from '../memory/time';
import { readLocalSetup } from '../overview/LocalSetup';
import { connectApi, connectError, peerLabels, type FileRequest, type Pairing, type Peer } from './api';
import { useConnect } from './useConnect';
import { ShareDialog } from './ShareDialog';
import { TransferList } from './TransferList';
import { SyncDiagnostics } from './SyncDiagnostics';
import { AnywhereLocal, AnywherePeer } from './Anywhere';
import { BridgeWakeButton } from './BridgeWake';

const BridgePanel = lazy(async () => ({ default: (await import('./BridgePanel')).BridgePanel }));

function PairingRequest({ pairing, busy, perform, report }: {
  pairing: Pairing; busy: boolean; perform: (operation: () => Promise<unknown>) => Promise<void>; report: () => void;
}) {
  const [compared, setCompared] = useState(false);
  return <li className="connect-pairing">
    <p>{pairing.incoming ? 'Pedido de' : 'Pedido enviado a'} <SensitiveValue kind="name" label="Dispositivo do pareamento" value={pairing.name} /></p>
    {pairing.confirmed ? <p role="status">Código confirmado aqui. Aguardando o outro computador.</p> : <>
      <p>Clique no olho e compare o código nos dois computadores antes de confirmar.</p>
      <p><SensitiveValue kind="pairing" label="Código de verificação" className="connect-pairing-code"
        load={() => connectApi.pairingCode(pairing.id)} format={value => value.slice(0, 4) + ' ' + value.slice(4)}
        onReveal={() => setCompared(true)} onReadError={report} /></p>
      <div className="device-actions">
        <button className="ui-button" type="button" disabled={busy} onClick={() =>
          void perform(() => connectApi.decide(pairing.id, null))}>Recusar</button>
        <button className="ui-button ui-button-primary" type="button" disabled={busy || !compared} onClick={() =>
          void perform(async () => connectApi.decide(pairing.id, await connectApi.pairingCode(pairing.id)))}>Os códigos conferem</button>
      </div>
    </>}
  </li>;
}

export function ConnectPanel({ focus }: { focus: boolean }) {
  const { status, error, refresh } = useConnect();
  const [name, setName] = useState(() => readLocalSetup()?.label ?? '');
  const [manual, setManual] = useState('');
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [remove, setRemove] = useState<Peer>();
  const [sharing, setSharing] = useState<Peer>();
  const [fileRequest, setFileRequest] = useState<FileRequest>();
  const heading = useRef<HTMLHeadingElement>(null);
  const pairingBusy = busy || status?.pairingConnecting || !!status?.pairings.length;
  useEffect(() => {
    if (focus) heading.current?.focus();
  }, [focus]);
  useEffect(() => {
    if (status?.localName) setName(status.localName);
  }, [status?.localName]);

  async function perform(operation: () => Promise<unknown>, onSuccess?: () => void) {
    setBusy(true);
    setFeedback('');
    try { await operation(); onSuccess?.(); }
    catch (cause) { setFeedback(connectError(cause)); }
    finally { refresh(); setBusy(false); }
  }

  if (!native) return null;
  return <section className="module-panel glass-surface connect-panel" aria-labelledby="connect-panel-title">
    <div className="device-heading">
      <h2 id="connect-panel-title" tabIndex={-1} ref={heading}>SYNC Connect</h2>
      {status?.active && <span className="device-badge">Rede local</span>}
    </div>
    {error && <p className="control-feedback" role="alert">{error} <button className="ui-button" type="button" onClick={refresh}>Tentar novamente</button></p>}
    {!status && !error && <p className="motion-loading" role="status">Consultando o Connect…</p>}
    {status?.issue && <p className="control-feedback" role="status"><PrivateText value={status.issue} /></p>}
    {status && !status.active && <form className="device-settings" onSubmit={event => {
      event.preventDefault();
      void perform(() => connectApi.enable(name.trim(), true));
    }}>
      <p>Ao ativar, o nome escolhido ficará visível para instalações do SYNC na mesma rede.</p>
      <SensitiveInput kind="name" label="Nome deste computador" required maxLength={72} value={name} onChange={setName} />
      <div className="device-actions">
        <button className="ui-button ui-button-primary" disabled={busy || !name.trim()}>{busy ? 'Ativando…' : 'Ativar Connect'}</button>
        {status.enabled && <button className="ui-button" type="button" disabled={busy}
          onClick={() => void perform(() => connectApi.enable(name, false))}>Desativar Connect</button>}
      </div>
    </form>}
    {status?.active && <>
      <p>Este computador · <SensitiveValue kind="name" label="Nome no Connect" value={status.localName} />
        {status.address && <> · <SensitiveValue kind="endpoint" label="Endereço e porta locais" value={status.address} /></>}</p>
      {!status.discoveryAvailable && <p>A descoberta está indisponível. Você pode digitar um endereço local.</p>}
      <AnywhereLocal status={status} busy={busy} perform={perform} />
      <Suspense fallback={<p role="status" className="motion-loading">Carregando o Bridge…</p>}>
        <BridgePanel peers={status.peers} />
      </Suspense>
      <details>
        <summary className="module-summary">Parear por endereço</summary>
        <form className="device-settings" onSubmit={event => {
          event.preventDefault();
          if (pairingBusy) return;
          void perform(() => connectApi.pair(null, manual.trim()));
        }}>
          <SensitiveInput kind="endpoint" label="Endereço e porta" required maxLength={25}
            placeholder="Endereço local e porta" value={manual} onChange={setManual} />
          <button type="submit" className="ui-button" disabled={pairingBusy || !manual.trim()}>Solicitar pareamento</button>
        </form>
      </details>
      {status.pairingConnecting && <p className="motion-loading" role="status">Conectando para obter o código de pareamento…</p>}
      {status.pairings.length > 0 && <>
        <h3>Solicitações de pareamento</h3>
        <ul className="connect-list">{status.pairings.map(pairing => <PairingRequest key={pairing.id} pairing={pairing}
          busy={busy} perform={perform} report={() => { setFeedback('O código está indisponível. Atualize ou inicie outro pareamento.'); refresh(); }} />)}</ul>
      </>}
      {status.nearby.length > 0 && <>
        <h3>Dispositivos próximos</h3>
        <ul className="connect-list">{status.nearby.map(device => <li key={device.fingerprint}>
          <div className="device-heading"><strong><SensitiveValue kind="name" label="Nome do dispositivo próximo" value={device.name} /></strong>
            {device.compatible ? <button type="button" className="ui-button" disabled={pairingBusy}
              onClick={() => void perform(() => connectApi.pair(device.fingerprint, null))}>Parear</button>
              : <span>Versão incompatível</span>}
          </div>
        </li>)}</ul>
      </>}
      <div className="device-actions"><button className="ui-button" type="button" disabled={busy}
        onClick={() => void perform(() => connectApi.enable(status.localName, false))}>Desativar Connect</button></div>
    </>}
    {!!status?.peers.length && <>
      <h3>Dispositivos pareados</h3>
      <ul className="connect-list">{status.peers.map(peer => <li key={peer.fingerprint}>
        <div className="device-heading"><strong><SensitiveValue kind="name" label="Nome do dispositivo pareado" value={peer.name} /></strong><span>{routeLabel(peer.route) ?? peerLabels[peer.state]}</span></div>
        {peer.lastSeenAtUtcMs !== null && <small>Última comunicação {formatDateTime(peer.lastSeenAtUtcMs)}</small>}
        <div className="device-actions">{peer.state === 'online' && peer.operationsReady !== false && <button className="ui-button" type="button" disabled={busy}
          onClick={() => void perform(async () => {
            const count = await connectApi.sendFiles(peer.fingerprint);
            if (count) setFeedback(count === 1 ? '1 arquivo enviado para aprovação.' : `${count} arquivos enviados para aprovação.`);
          })}>Enviar arquivos</button>}
          {peer.state !== 'online' && <BridgeWakeButton peer={peer} />}
          <button className="ui-button" type="button"
          onClick={() => setSharing(peer)}>Permissões de compartilhamento</button>
          <button className="ui-button" type="button"
          onClick={() => setRemove(peer)}>Remover pareamento</button></div>
        {peer.sync && <SyncDiagnostics sync={peer.sync} busy={busy}
          onSync={() => void perform(() => connectApi.syncNow(peer.fingerprint))}
          onCancel={() => void perform(() => connectApi.cancelSync(peer.fingerprint))} />}
        {status.active && <AnywherePeer peer={peer} busy={busy} perform={perform} />}
      </li>)}</ul>
    </>}
    {!!status?.fileRequests.length && <>
      <h3>Solicitações de arquivos do Memory</h3>
      <ul className="connect-list">{status.fileRequests.map(request => <li key={request.id}>
        <div className="device-heading"><strong><PrivateText value={request.title} /></strong><SensitiveValue kind="name" label="Dispositivo solicitante" value={request.peerName} /></div>
        <button type="button" className="ui-button" disabled={busy} onClick={() => setFileRequest(request)}>Revisar solicitação</button>
      </li>)}</ul>
    </>}
    {status && <TransferList active={status.transfers} history={status.transferHistory} busy={busy} perform={perform} />}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    {fileRequest && <Dialog title="Autorizar envio de arquivo" onCancel={() => setFileRequest(undefined)} busy={busy}>
      {close => <>
        <p><SensitiveValue kind="name" label="Dispositivo solicitante" value={fileRequest.peerName} /> pediu <strong><PrivateText value={fileRequest.title} /></strong> pelo Memory.</p>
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
    {remove && <Dialog title="Remover pareamento" onCancel={() => setRemove(undefined)} busy={busy}>
      {close => <>
        <p>Remover <SensitiveValue kind="name" label="Dispositivo do pareamento" value={remove.name} /> encerra o acesso dele ao Connect local.</p>
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={() =>
            void perform(() => connectApi.revoke(remove.fingerprint), () => close(() => setRemove(undefined)))}>Remover</button>
        </div>
      </>}
    </Dialog>}
  </section>;
}
