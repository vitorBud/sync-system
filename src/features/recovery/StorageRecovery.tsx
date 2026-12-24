import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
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
  const text = recoveryText[store];

  useEffect(() => {
    let active = true;
    invoke<StorageCopy[]>('storage_copies', { store })
      .then(found => { if (active) { setCopies(found); setChosen(found[0]?.id ?? ''); } })
      .catch(() => { if (active) setCopies([]); });
    return () => { active = false; };
  }, [store]);

  if (!copies) return null;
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
          <button type="button" className="ui-button ui-button-primary" disabled={busy || !chosen} onClick={async () => {
            setBusy(true);
            setError('');
            try {
              await invoke('storage_restore', { store, id: chosen, confirmed: true });
              close(() => { setOpen(false); onRestored(); });
            } catch (cause) {
              setError(typeof cause === 'string' ? cause : 'A cópia não pôde ser restaurada. O arquivo atual foi preservado.');
            } finally { setBusy(false); }
          }}>{busy ? 'Restaurando…' : 'Restaurar'}</button>
        </div>
      </>}
    </Dialog>}
  </>;
}
