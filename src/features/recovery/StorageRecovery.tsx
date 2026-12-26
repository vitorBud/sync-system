import { useEffect, useState } from 'react';
import { invoke } from '../../platform/invoke.ts';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { formatDateTime } from '../memory/time';
import { recoveryText, type StorageCopy, type StorageStore } from './copies';

/** Oferece a cópia de segurança mais recente quando um banco local não abre. */
export function StorageRecovery({ store, onRestored }: { store: StorageStore; onRestored: () => void }) {
  const [copies, setCopies] = useState<StorageCopy[]>();
  const [open, setOpen] = useState(false);
  const [chosen, setChosen] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [damaged, setDamaged] = useState(false);
  const text = recoveryText[store];

  useEffect(() => {
    let active = true;
    invoke<StorageCopy[]>('storage_copies', { store })
      .then(found => { if (active) { setCopies(found); setChosen(found[0]?.id ?? ''); } })
      .catch(() => { if (active) setCopies([]); });
    invoke<boolean>('storage_damaged', { store }).then(found => { if (active) setDamaged(found); }).catch(() => {});
    return () => { active = false; };
  }, [store]);

  async function run(close: (done: () => void) => void, command: string, extra: Record<string, unknown>, failure: string) {
    setBusy(true);
    setError('');
    try {
      await invoke(command, { store, ...extra, confirmed: true });
      close(() => { setOpen(false); onRestored(); });
    } catch (cause) {
      setError(typeof cause === 'string' ? cause : failure);
    } finally { setBusy(false); }
  }

  if (!copies) return null;
  if (!copies.length && damaged) return <>
    <small>O arquivo local está danificado e não há cópia de segurança para restaurar.</small>
    <button type="button" className="ui-button" onClick={() => { setError(''); setOpen(true); }}>Recomeçar vazio</button>
    {open && <Dialog title={text.startTitle} busy={busy} onCancel={() => setOpen(false)}>
      {close => <>
        <p>{text.startLost}</p>
        <p>O arquivo danificado é guardado por até 30 dias, sem ser apagado agora.</p>
        {error && <p className="control-feedback" role="alert">{error}</p>}
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => void run(close, 'storage_start_over', {},
            'Não foi possível recomeçar. O arquivo atual foi preservado.')}>{busy ? 'Recomeçando…' : 'Recomeçar vazio'}</button>
        </div>
      </>}
    </Dialog>}
  </>;
  if (!copies.length) return <small>Nenhuma cópia de segurança compatível foi encontrada. Atualize o SYNC ou tente novamente. O arquivo atual continua guardado.</small>;
  return <>
    <button type="button" className="ui-button" onClick={() => { setError(''); setOpen(true); }}>Restaurar cópia de segurança</button>
    {open && <Dialog title={text.title} busy={busy} onCancel={() => setOpen(false)}>
      {close => <>
        <label className="recovery-choice"><span>Cópia feita em</span>
          <select className="orb-motion-select" value={chosen} disabled={busy} onChange={event => setChosen(event.target.value)}>
            {copies.map(copy => <option key={copy.id} value={copy.id}>{formatDateTime(copy.atUtcMs)}</option>)}
          </select>
        </label>
        <p>{text.lost} O arquivo atual é guardado por até 30 dias, sem ser apagado agora.</p>
        <p>{text.after}</p>
        {error && <p className="control-feedback" role="alert">{error}</p>}
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-primary" disabled={busy || !chosen} onClick={() => void run(close, 'storage_restore', { id: chosen },
            'A cópia não pôde ser restaurada. O arquivo atual foi preservado.')}>{busy ? 'Restaurando…' : 'Restaurar'}</button>
        </div>
      </>}
    </Dialog>}
  </>;
}
