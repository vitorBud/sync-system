import { Dialog, DialogDismiss, type CloseDialog } from '../../components/Dialog';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import type { RemoteComputer } from './api';

export function RemoveComputerDialog({ computer, busy, error, onCancel, onConfirm }: {
  computer: RemoteComputer;
  busy: boolean;
  error?: string;
  onCancel: () => void;
  onConfirm: (close: CloseDialog) => void;
}) {
  return <Dialog title="Remover computador?" busy={busy} onCancel={onCancel}>
    {close => <><p className="sync-dialog-description">Remover o cadastro de <SensitiveValue kind="name"
      label="Nome do computador cadastrado" value={computer.name} /> deste SYNC?</p>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="sync-dialog-actions">
      <DialogDismiss className="ui-button" autoFocus disabled={busy}>Cancelar</DialogDismiss>
      <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={() => onConfirm(close)}>
        {busy ? 'Removendo…' : 'Remover cadastro'}
      </button>
    </div></>}
  </Dialog>;
}
