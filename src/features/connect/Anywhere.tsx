import { useEffect, useState } from 'react';
import { SensitiveInput } from '../../design-system/privacy/SensitiveValue';
import { connectApi, type ConnectStatus, type Peer } from './api';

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
    <summary className="module-summary">SYNC Anywhere</summary>
    <p>Em cada computador pareado, conecte sua rede privada e informe aqui o endereço IPv4 dela com uma porta, por exemplo 44763. Depois, salve o endereço do outro computador no pareamento dele.</p>
    <p role="status">{status.privateListenerReady ? 'Recebimento pela rede privada ativo.' : status.privateListener
      ? status.privateListenerIssue ?? 'Verificando o endereço e a porta da rede privada…' : 'Recebimento pela rede privada desativado.'}</p>
    <EndpointForm saved={status.privateListener ?? null} label="Endereço e porta deste computador na rede privada"
      busy={busy} perform={perform} onSave={connectApi.setPrivateListener} />
  </details>;
}

export function AnywherePeer({ peer, busy, perform }: { peer: Peer; busy: boolean; perform: Operation }) {
  return <details className="connect-anywhere">
    <summary>Rota privada{peer.privateEndpoint ? ' · Configurada' : ' · Sem configuração'}</summary>
    <EndpointForm saved={peer.privateEndpoint ?? null} label="Endereço e porta do outro computador na rede privada"
      busy={busy} perform={perform} onSave={endpoint => connectApi.setPrivateEndpoint(peer.fingerprint, endpoint)} />
  </details>;
}
