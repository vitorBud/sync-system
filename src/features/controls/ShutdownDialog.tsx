import { Dialog, DialogDismiss, type CloseDialog } from '../../components/Dialog';

export function ShutdownDialog({ machine, busy, error, confirm, cancel }: {
  machine: string; busy: boolean; error: string; confirm: (close: CloseDialog) => void; cancel: () => void;
}) {
  return <Dialog title="Desligar este computador?"
    description={machine + '. Salve seu trabalho antes de continuar. Esta ação encerra o Windows deste computador.'}
    busy={busy} onCancel={cancel}>
    {close => <>{error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="sync-dialog-actions">
      <DialogDismiss className="ui-button" autoFocus disabled={busy}>Cancelar</DialogDismiss>
      <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={() => confirm(close)}>Sim, desligar este PC</button>
    </div></>}
  </Dialog>;
}
