import { formatDateTime } from '../memory/time';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { connectApi, transferLabels, type Transfer } from './api';
import { formatSize, skippedText, transferSize, waitingText } from './transferText';

export function TransferList({ active, history, busy, perform }: {
  active: Transfer[]; history: Transfer[]; busy: boolean;
  perform: (operation: () => Promise<unknown>) => Promise<void>;
}) {
  if (!active.length && !history.length) return null;
  return <section aria-label="Transferências do SYNC Connect">
    {active.length > 0 && <>
      <h3>Transferências</h3>
      <ul className="connect-list">{active.map(transfer => <li key={transfer.id}>
        <div className="device-heading"><strong><PrivateText value={transfer.name} /></strong><span>{transferSize(transfer)}</span></div>
        <small>{transfer.incoming ? 'De' : 'Para'} <SensitiveValue kind="name" label="Dispositivo da transferência" value={transfer.peerName} /> · {transferLabels[transfer.state]}</small>
        {(transfer.state === 'streaming' || transfer.state === 'paused' || transfer.state === 'checking') && <>
          <progress className="transfer-progress" aria-label={`Progresso de ${maskedText(transfer.name)}`} value={transfer.bytes} max={Math.max(1, transfer.size)} />
          <small>{formatSize(transfer.bytes)} de {formatSize(transfer.size)}
            {transfer.items > 1 && <> · {transfer.itemsDone.toLocaleString('pt-BR')} de {transfer.items.toLocaleString('pt-BR')} itens</>}
            {transfer.state === 'streaming' && <> · {formatSize(transfer.bytesPerSecond)}/s</>}</small>
        </>}
        {waitingText(transfer) && <small>{waitingText(transfer)}</small>}
        <div className="device-actions">
          {transfer.state === 'awaitingDestination' ? <>
            <button type="button" className="ui-button ui-button-primary" disabled={busy}
              onClick={() => void perform(() => connectApi.respondTransfer(transfer.id, true))}>Aceitar e escolher pasta</button>
            <button type="button" className="ui-button" disabled={busy}
              onClick={() => void perform(() => connectApi.respondTransfer(transfer.id, false))}>Recusar</button>
          </> : <>
            {transfer.state === 'paused' && !transfer.incoming && <button type="button" className="ui-button" disabled={busy}
              onClick={() => void perform(() => connectApi.retryTransfer(transfer.id))}>Tentar agora</button>}
            <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(() => connectApi.cancelTransfer(transfer.id))}>
              {transfer.state === 'queued' ? 'Retirar da fila' : 'Cancelar transferência'}</button>
          </>}
        </div>
      </li>)}</ul>
    </>}
    {!!history.length && <details>
      <summary>Histórico de transferências</summary>
      <ul className="connect-list">{history.map(transfer => <li key={transfer.id}>
        <div className="device-heading"><strong><PrivateText value={transfer.name} /></strong><span>{transferLabels[transfer.state]}</span></div>
        <small>{transfer.incoming ? 'De' : 'Para'} <SensitiveValue kind="name" label="Dispositivo da transferência" value={transfer.peerName} /> · {transferSize(transfer)} · {formatDateTime(transfer.atUtcMs)}</small>
        {transfer.skipped > 0 && transfer.items > 1 && <small>{skippedText(transfer.skipped)}</small>}
        {(transfer.saved || transfer.canRetry) && <div className="device-actions">
          {transfer.saved && <button type="button" className="ui-button" disabled={busy}
            onClick={() => void perform(() => connectApi.openReceived(transfer.id))}>Abrir pasta</button>}
          {transfer.canRetry && <button type="button" className="ui-button" disabled={busy}
            onClick={() => void perform(() => connectApi.retryTransfer(transfer.id))}>Enviar de novo</button>}
        </div>}
      </li>)}</ul>
    </details>}
  </section>;
}
