import { useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { connectApi, connectError, type FileRequest, type Pairing, type RouteOffer } from './api';
import { actionCount, pendingActions } from './pending';
import { RouteAnswer } from './RouteSetup';
import { TransferList } from './TransferList';
import { useConnect } from './useConnect';

type Perform = (operation: () => Promise<unknown>, onSuccess?: () => void) => Promise<void>;

function PairingRequest({ pairing, busy, perform, report }: {
  pairing: Pairing; busy: boolean; perform: Perform; report: () => void;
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

/** Tudo do Connect que espera uma resposta neste computador, no topo de Dispositivos. */
export function ConnectPending() {
  const { status, refresh } = useConnect();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [fileRequest, setFileRequest] = useState<FileRequest>();
  const [offer, setOffer] = useState<RouteOffer>();

  async function perform(operation: () => Promise<unknown>, onSuccess?: () => void) {
    setBusy(true);
    setFeedback('');
    try { await operation(); onSuccess?.(); }
    catch (cause) { setFeedback(connectError(cause)); }
    finally { refresh(); setBusy(false); }
  }

  const waiting = !!status && (status.pairings.length > 0 || status.fileRequests.length > 0 || !!status.routeOffers?.length || status.transfers.length > 0);
  if (!waiting && !feedback && !offer && !status?.pairingConnecting) return null;
  return <section className="connect-pending glass-surface" aria-labelledby="connect-pending-title">
    <h2 id="connect-pending-title" tabIndex={-1}>{actionCount(pendingActions(status)) || !status?.transfers.length ? 'Aguardando você' : 'Transferências'}</h2>
    {status?.pairingConnecting && <p className="motion-loading" role="status">Conectando para obter o código de pareamento…</p>}
    {!!status?.pairings.length && <ul className="connect-list">{status.pairings.map(pairing => <PairingRequest key={pairing.id}
      pairing={pairing} busy={busy} perform={perform}
      report={() => { setFeedback('O código está indisponível. Atualize ou inicie outro pareamento.'); refresh(); }} />)}</ul>}
    {!!status?.fileRequests.length && <ul className="connect-list">{status.fileRequests.map(request => <li key={request.id}>
      <div className="device-heading"><strong><PrivateText value={request.title} /></strong>
        <SensitiveValue kind="name" label="Dispositivo solicitante" value={request.peerName} /></div>
      <small>Pedido pelo Memory. Depois de autorizar, aceite o recebimento no outro computador.</small>
      <div className="device-actions"><button type="button" className="ui-button ui-button-primary" disabled={busy}
        onClick={() => setFileRequest(request)}>Revisar pedido</button></div>
    </li>)}</ul>}
    {!!status?.routeOffers?.length && <ul className="connect-list">{status.routeOffers.map(item => <li key={item.id}>
      <div className="device-heading"><strong>Usar fora de casa</strong>
        <SensitiveValue kind="name" label="Computador que pediu a rota" value={item.peerName} /></div>
      <small>Ele quer se conectar a este computador também pela rede privada.</small>
      <div className="device-actions"><button type="button" className="ui-button ui-button-primary" disabled={busy}
        onClick={() => setOffer(item)}>Revisar pedido</button></div>
    </li>)}</ul>}
    {status && <TransferList active={status.transfers} history={[]} busy={busy} perform={perform} />}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    {offer && <RouteAnswer offer={offer} dismiss={() => { setOffer(undefined); refresh(); }} />}
    {fileRequest && <Dialog title="Autorizar envio de arquivo" onCancel={() => setFileRequest(undefined)} busy={busy}>
      {close => <>
        <p><SensitiveValue kind="name" label="Dispositivo solicitante" value={fileRequest.peerName} /> pediu <strong><PrivateText value={fileRequest.title} /></strong> pelo Memory.</p>
        <p className="sync-dialog-description">Ao autorizar, o envio começa e o outro computador tem cerca de 1 minuto para aceitar o recebimento e escolher a pasta.</p>
        <div className="sync-dialog-actions">
          {[false, true].map(approve => <button key={String(approve)} type="button" className={`ui-button${approve ? ' ui-button-primary' : ''}`}
            disabled={busy} onClick={() => void perform(async () => {
              const available = await connectApi.approveFileRequest(fileRequest.id, approve);
              if (!available) setFeedback('O arquivo mudou, ficou indisponível ou a solicitação expirou.');
            }, () => close(() => setFileRequest(undefined)))}>{approve ? 'Autorizar envio' : 'Recusar'}</button>)}
        </div>
      </>}
    </Dialog>}
  </section>;
}
