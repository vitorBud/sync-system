import { useEffect, useState } from 'react';
import { SensitiveInput } from '../../design-system/privacy/SensitiveValue';
import { connectApi, connectError, routeTestText, type ConnectStatus, type Peer } from './api';
import { InternetPeer } from './Internet';
import { RouteSetup } from './RouteSetup';

type Operation = (operation: () => Promise<unknown>) => Promise<void>;

function EndpointForm({ saved, label, busy, onSave, perform }: {
  saved: string | null; label: string; busy: boolean;
  onSave: (endpoint: string | null) => Promise<void>; perform: Operation;
}) {
  const [value, setValue] = useState(saved ?? '');
  useEffect(() => setValue(saved ?? ''), [saved]);
  return <form className="device-settings" onSubmit={event => {
    event.preventDefault();
    if (!busy && value.trim()) void perform(() => onSave(value.trim()));
  }}>
    <SensitiveInput kind="endpoint" label={label} value={value} onChange={setValue}
      placeholder="IPv4:porta" maxLength={21} disabled={busy} />
    <div className="device-actions">
      <button className="ui-button ui-button-primary" disabled={busy || !value.trim() || value.trim() === saved}>Salvar endereço</button>
      {saved && <button type="button" className="ui-button" disabled={busy}
        onClick={() => void perform(() => onSave(null))}>Remover endereço</button>}
    </div>
  </form>;
}

export function AnywhereLocal({ status, busy, perform }: { status: ConnectStatus; busy: boolean; perform: Operation }) {
  return <details className="connect-anywhere">
    <summary className="module-summary">Rede privada (VPN)</summary>
    <p>Com uma VPN sua ligada nos dois computadores, abra o computador pareado e escolha "Usar fora de casa". O SYNC encontra o endereço e a porta.</p>
    <p role="status">{status.privateListenerReady ? 'Recebimento pela rede privada ativo.' : status.privateListener
      ? status.privateListenerIssue ?? 'Verificando o endereço e a porta da rede privada…' : 'Recebimento pela rede privada desativado.'}</p>
    <details className="connect-anywhere">
      <summary>Preencher manualmente</summary>
      <EndpointForm saved={status.privateListener ?? null} label="Endereço e porta deste computador na rede privada"
        busy={busy} perform={perform} onSave={connectApi.setPrivateListener} />
    </details>
  </details>;
}

export function AnywherePeer({ peer, status, busy, perform, refresh }: {
  peer: Peer; status: ConnectStatus; busy: boolean; perform: Operation; refresh: () => void;
}) {
  const [setup, setSetup] = useState(false);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState('');
  async function test() {
    setTesting(true);
    setResult('');
    try { setResult(routeTestText[await connectApi.testRoute(peer.fingerprint)]); }
    catch (cause) { setResult(connectError(cause)); }
    finally { setTesting(false); }
  }
  return <details className="connect-anywhere">
    <summary>Usar fora de casa{peer.privateEndpoint || peer.internet?.state === 'ready' ? ' · Configurado' : ' · Sem configuração'}</summary>
    <InternetPeer key={peer.fingerprint} peer={peer} status={status} busy={busy} perform={perform} refresh={refresh} />
    <strong>Pela sua VPN</strong>
    <p>Precisa da VPN ligada nos dois computadores. O SYNC não abre portas para a internet.</p>
    <div className="device-actions">
      <button type="button" className={`ui-button${peer.privateEndpoint ? '' : ' ui-button-primary'}`} disabled={busy}
        onClick={() => setSetup(true)}>{peer.privateEndpoint ? 'Configurar de novo' : 'Configurar'}</button>
      {peer.privateEndpoint && <button type="button" className="ui-button" disabled={busy || testing}
        onClick={() => void test()}>{testing ? 'Testando…' : 'Testar rota'}</button>}
    </div>
    {result && <p role="status">{result}</p>}
    <details className="connect-anywhere">
      <summary>Preencher manualmente</summary>
      <EndpointForm saved={peer.privateEndpoint ?? null} label="Endereço e porta do outro computador na rede privada"
        busy={busy} perform={perform} onSave={endpoint => connectApi.setPrivateEndpoint(peer.fingerprint, endpoint)} />
    </details>
    {setup && <RouteSetup peer={peer} dismiss={() => setSetup(false)} />}
  </details>;
}
