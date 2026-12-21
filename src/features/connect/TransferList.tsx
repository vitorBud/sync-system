import { formatDateTime } from '../memory/time';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { connectApi, transferLabels, type Transfer } from './api';

export function formatSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  const size = bytes < 1024 * 1024 ? bytes / 1024 : bytes / (1024 * 1024);
  return `${size.toLocaleString('pt-BR', { maximumFractionDigits: 1 })} ${bytes < 1024 * 1024 ? 'KiB' : 'MiB'}`;
}

export function TransferList({ active, history, busy, perform }: {
  active: Transfer[]; history: Transfer[]; busy: boolean;
  perform: (operation: () => Promise<unknown>) => Promise<void>;
}) {
  if (!active.length && !history.length) return null;
  return <section aria-label="Transferências do SYNC Connect">
    {active.length > 0 && <>
      <h3>Transferências</h3>
      <ul className="connect-list">{active.map(transfer => <li key={transfer.id}>
        <div className="device-heading"><strong><PrivateText value={transfer.name} /></strong><span>{formatSize(transfer.size)}</span></div>
        <small>{transfer.incoming ? 'De' : 'Para'} <SensitiveValue kind="name" label="Dispositivo da transferência" value={transfer.peerName} /> · {transferLabels[transfer.state]}</small>
        {transfer.state === 'streaming' && <>
          <progress aria-label={`Progresso de ${maskedText(transfer.name)}`} value={transfer.bytes} max={Math.max(1, transfer.size)} />
          <small>{formatSize(transfer.bytes)} de {formatSize(transfer.size)} · {formatSize(transfer.bytesPerSecond)}/s</small>
        </>}
        <div className="device-actions">
          {transfer.state === 'awaitingDestination' ? <>
            <button type="button" className="ui-button ui-button-primary" disabled={busy}
              onClick={() => void perform(() => connectApi.respondTransfer(transfer.id, true))}>Aceitar e escolher pasta</button>
            <button type="button" className="ui-button" disabled={busy}
              onClick={() => void perform(() => connectApi.respondTransfer(transfer.id, false))}>Recusar</button>
          </> : <button type="button" className="ui-button" disabled={busy}
            onClick={() => void perform(() => connectApi.cancelTransfer(transfer.id))}>Cancelar transferência</button>}
        </div>
      </li>)}</ul>
    </>}
    {!!history.length && <details>
      <summary>Histórico de transferências</summary>
      <ul className="connect-list">{history.map(transfer => <li key={transfer.id}>
        <div className="device-heading"><strong><PrivateText value={transfer.name} /></strong><span>{transferLabels[transfer.state]}</span></div>
        <small>{transfer.incoming ? 'De' : 'Para'} <SensitiveValue kind="name" label="Dispositivo da transferência" value={transfer.peerName} /> · {formatSize(transfer.size)} · {formatDateTime(transfer.atUtcMs)}</small>
        {transfer.saved && <div className="device-actions"><button type="button" className="ui-button" disabled={busy}
          onClick={() => void perform(() => connectApi.openReceived(transfer.id))}>Abrir pasta</button></div>}
      </li>)}</ul>
    </details>}
  </section>;
}
