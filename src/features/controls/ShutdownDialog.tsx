import { Dialog } from '../../components/Dialog';

export function ShutdownDialog({ machine, busy, error, confirm, cancel }: {
  machine: string; busy: boolean; error: string; confirm: () => void; cancel: () => void;
}) {
  return <Dialog title="Desligar este computador?"
    description={machine + '. Salve seu trabalho antes de continuar. Esta ação encerra o Windows deste computador.'}
    busy={busy} onCancel={cancel}>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="sync-dialog-actions">
      <button className="ui-button" type="button" autoFocus disabled={busy} onClick={cancel}>Cancelar</button>
      <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={confirm}>Sim, desligar este PC</button>
    </div>
  </Dialog>;
}
