import { Dialog } from '../../components/Dialog';
import type { RemoteComputer } from './api';

export function RemoveComputerDialog({ computer, busy, error, onCancel, onConfirm }: {
  computer: RemoteComputer;
  busy: boolean;
  error?: string;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return <Dialog title="Remover computador?" description={`O cadastro de ${computer.name} será removido deste SYNC.`}
    busy={busy} onCancel={onCancel}>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="sync-dialog-actions">
      <button className="ui-button" type="button" autoFocus disabled={busy} onClick={onCancel}>Cancelar</button>
      <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={onConfirm}>
        {busy ? 'Removendo…' : 'Remover cadastro'}
      </button>
    </div>
  </Dialog>;
}
