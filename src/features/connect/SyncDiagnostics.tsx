import { formatDateTime } from '../memory/time';
import { shareGapLabels, type SyncDiagnostics as Diagnostics } from './api';

const labels: Record<Diagnostics['state'], string> = {
  paused: 'Connect desativado',
  queued: 'Na fila',
  syncing: 'Sincronizando…',
  error: 'Requer atenção',
  synced: 'Sincronizado',
  waiting: 'Aguardando a primeira sincronização',
};

export function SyncDiagnostics({ sync, busy, onSync, onCancel }: {
  sync: Diagnostics; busy: boolean; onSync: () => void; onCancel: () => void;
}) {
  return <>
    {sync.shareGap && <p className="control-feedback" role="status">{shareGapLabels[sync.shareGap]}</p>}
    <details className="connect-diagnostics">
    <summary className="module-summary">Diagnóstico de sincronização</summary>
    <dl className="memory-details">
      <div><dt>Estado atual</dt><dd role="status">{sync.shareGap && sync.state === 'synced' ? labels.error : labels[sync.state]}</dd></div>
      <div><dt>Última sincronização concluída</dt><dd>{sync.lastSuccessAtUtcMs === null ? 'Sem registro'
        : formatDateTime(sync.lastSuccessAtUtcMs)}</dd></div>
      <div><dt>Registros enviados confirmados</dt><dd>{sync.sentRecords.toLocaleString('pt-BR')}</dd></div>
      <div><dt>Registros recebidos no índice</dt><dd>{sync.receivedRecords.toLocaleString('pt-BR')}</dd></div>
      <div><dt>Arquivos recebidos</dt><dd>{sync.receivedFiles.toLocaleString('pt-BR')}</dd></div>
      <div><dt>Arquivos compartilhados</dt><dd>{sync.sharedFiles.toLocaleString('pt-BR')}</dd></div>
    </dl>
    <small>O contador de envios acompanha as confirmações do destino no ciclo atual, incluindo alterações.</small>
    {sync.sharedFiles >= sync.fileLimit && <p>Esta seleção publica até {sync.fileLimit.toLocaleString('pt-BR')} arquivos, em ordem de observação mais recente.</p>}
    {sync.receiveError && <p className="control-feedback"><strong>Recebimento</strong> · {sync.receiveError}</p>}
    {sync.exportError && <p className="control-feedback"><strong>Exportação</strong> · {sync.exportError}</p>}
    <div className="device-actions">
      {sync.state === 'queued' || sync.state === 'syncing' ?
        <button type="button" className="ui-button" disabled={busy} onClick={onCancel}>Cancelar sincronização atual</button> :
        <button type="button" className="ui-button" disabled={busy || sync.state === 'paused'} onClick={onSync}>Sincronizar novamente</button>}
    </div>
  </details>
  </>;
}
