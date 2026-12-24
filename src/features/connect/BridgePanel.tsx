import { useState } from 'react';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { formatDateTime } from '../memory/time';
import { connectApi, connectError, type BridgeStatus, type BridgeTarget, type Peer } from './api';

const historyLabels = { received: 'Recebido, envio sem confirmação', sent: 'Pacote enviado', failed: 'Falha na rede de destino' };

function TargetEditor({ peer, peers, saved, busy, save, remove }: {
  peer: Peer; peers: Peer[]; saved?: BridgeTarget; busy: boolean;
  save: (target: BridgeTarget) => void; remove: () => void;
}) {
  const [mac, setMac] = useState(saved?.mac ?? '');
  const [broadcast, setBroadcast] = useState(saved?.broadcast ?? '');
  const [requesters, setRequesters] = useState(saved?.requesters ?? []);
  return <form className="device-settings" onSubmit={event => {
    event.preventDefault();
    if (!busy && mac.trim() && broadcast.trim()) save({ fingerprint: peer.fingerprint, mac: mac.trim(), broadcast: broadcast.trim(), requesters });
  }}>
    <SensitiveInput kind="mac" label="MAC da placa de rede do destino" value={mac} onChange={setMac} maxLength={17} required />
    <SensitiveInput kind="ipv4" label="Broadcast da rede do destino" value={broadcast} onChange={setBroadcast} maxLength={15} required />
    <fieldset className="connect-choices">
      <legend>Quem pode despertar este computador</legend>
      {peers.filter(other => other.fingerprint !== peer.fingerprint).map((other, index) => <div key={other.deviceId} className="connect-choice">
        <label className="check-label"><input type="checkbox" checked={requesters.includes(other.fingerprint)} disabled={busy}
          onChange={event => setRequesters(event.target.checked ? [...requesters, other.fingerprint] : requesters.filter(key => key !== other.fingerprint))} />
          Computador {index + 1}</label>
        <SensitiveValue kind="name" label="Nome do solicitante" value={other.name} />
      </div>)}
    </fieldset>
    <div className="device-actions">
      <button className="ui-button ui-button-primary" disabled={busy || !mac.trim() || !broadcast.trim()}>Salvar destino e permissões</button>
      {saved && <button className="ui-button" type="button" disabled={busy} onClick={remove}>Remover destino</button>}
    </div>
  </form>;
}

export function BridgePanel({ peers }: { peers: Peer[] }) {
  const [status, setStatus] = useState<BridgeStatus>();
  const [chosen, setChosen] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const peer = peers.find(item => item.fingerprint === chosen);
  const saved = status?.targets.find(target => target.fingerprint === peer?.fingerprint);
  async function update(action?: () => Promise<void>, success = '') {
    if (busy) return;
    setBusy(true);
    setMessage('');
    try {
      if (action) await action();
      setStatus(await connectApi.bridgeStatus());
      setMessage(success);
    } catch (cause) { setMessage(connectError(cause)); }
    finally { setBusy(false); }
  }
  const peerName = (key: string) => peers.find(item => item.fingerprint === key)?.name;
  return <details className="connect-anywhere" onToggle={event => {
    if (event.currentTarget.open) void update();
  }}>
    <summary className="module-summary">SYNC Bridge</summary>
    <p>Ative aqui se este computador vai ficar ligado em casa para despertar outros aparelhos pareados.</p>
    {status && <>
      <div className="device-actions">
        <button className="ui-button" type="button" disabled={busy} onClick={() => void update(() => connectApi.enableBridge(!status.enabled))}>
          {status.enabled ? 'Desativar Bridge neste computador' : 'Ativar Bridge neste computador'}
        </button>
      </div>
      {status.enabled && <>
        <p>O Bridge para de responder se este computador suspender.</p>
        <div className="setting-row">
          <div><strong id="bridge-awake">Manter acordado na tomada</strong>
            <p id="bridge-awake-help">Evita a suspensão por inatividade enquanto o SYNC está aberto. Na bateria, ao fechar a tampa ou ao suspender pelo menu, o computador dorme normalmente.</p></div>
          <button className="switch" type="button" role="switch" aria-checked={status.keepAwake} aria-labelledby="bridge-awake"
            aria-describedby="bridge-awake-help" disabled={busy}
            onClick={() => void update(() => connectApi.bridgeOptions(!status.keepAwake, status.link))}><span /></button>
        </div>
        {(status.links.length > 1 || status.link) && <div className="setting-row">
          <div><label htmlFor="bridge-link"><strong>Placa de rede</strong></label>
            <p id="bridge-link-help">Usada quando cabo e Wi-Fi estão na mesma rede.</p></div>
          <select id="bridge-link" className="orb-motion-select" value={status.link ?? ''} disabled={busy} aria-describedby="bridge-link-help"
            onChange={event => void update(() => connectApi.bridgeOptions(status.keepAwake, event.target.value || null), 'Placa de rede salva.')}>
            <option value="">Automática</option>
            {status.links.map(link => <option key={link.id} value={link.id}>{link.label || 'Placa sem nome'}</option>)}
            {status.link && !status.links.some(link => link.id === status.link) && <option value={status.link}>Placa salva, desconectada agora</option>}
          </select>
        </div>}
      </>}
      {peers.length < 2 ? <p>Pareie o destino e quem vai pedir o despertar antes de configurar um destino.</p> : <>
        <h4>Destinos do despertar</h4>
        <ul className="connect-list">{peers.map(item => <li key={item.deviceId} className="connect-choice">
          <SensitiveValue kind="name" label="Nome do destino" value={item.name} />
          <button type="button" className="ui-button" aria-pressed={chosen === item.fingerprint} disabled={busy}
            onClick={() => setChosen(item.fingerprint)}>{status.targets.some(target => target.fingerprint === item.fingerprint) ? 'Editar permissões' : 'Configurar destino'}</button>
        </li>)}</ul>
        {peer && <TargetEditor key={peer.deviceId} peer={peer} peers={peers} saved={saved} busy={busy}
          save={target => void update(() => connectApi.saveBridgeTarget(target), 'Destino e permissões salvos.')}
          remove={() => { setChosen(undefined); void update(() => connectApi.removeBridgeTarget(peer.fingerprint), 'Destino e permissões removidos.'); }} />}
      </>}
      <details className="connect-anywhere">
        <summary>Histórico do Bridge</summary>
        <button className="ui-button" type="button" disabled={busy} onClick={() => void update()}>Atualizar histórico</button>
        {!status.history.length && <p>Nenhuma solicitação registrada.</p>}
        <ul className="connect-list">{status.history.map(entry => <li key={entry.id}>
          <strong>{historyLabels[entry.result]}</strong> · <small>{formatDateTime(entry.atUtcMs)}</small>
          <p>Solicitante <SensitiveValue kind="name" label="Nome do solicitante" value={peerName(entry.requester) ?? 'Dispositivo removido'} />
            {' · '}Destino <SensitiveValue kind="name" label="Nome do destino" value={peerName(entry.target) ?? 'Dispositivo removido'} /></p>
        </li>)}</ul>
      </details>
    </>}
    {busy && <p role="status" className="motion-loading">Consultando o Bridge…</p>}
    {message && <p role="status">{message}</p>}
  </details>;
}
