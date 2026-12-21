import { useRef, useState, type FormEvent } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { isDeviceLabel } from '../../core/connectivity';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { useConnect } from '../connect/useConnect';
import { setups } from '../overview/LocalSetup';
import type { RemoteComputer, RemoteDraft } from './api';
import { useRemoteComputers } from './useRemoteComputers';

export const emptyDraft: RemoteDraft = { deviceId: null, name: '', kind: null, rustdeskId: null, connectFingerprint: null };

/** Cadastro ou edição de um computador: nome de exibição, ID RustDesk, tipo e vínculo com o Connect. */
export function ComputerDialog({ initial, onClose, onSaved, onRemove }: {
  initial: RemoteDraft;
  onClose: () => void;
  onSaved: (computerId: string | null) => void;
  onRemove: (computer: RemoteComputer) => void;
}) {
  const { remote, busy, save } = useRemoteComputers();
  const { status } = useConnect();
  const [draft, setDraft] = useState(initial);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const peerSlots = useRef(new Map<string, string>());
  const options = (status?.peers ?? []).map(peer => {
    let slot = peerSlots.current.get(peer.deviceId);
    if (!slot) {
      slot = `peer-${peerSlots.current.size + 1}`;
      peerSlots.current.set(peer.deviceId, slot);
    }
    return { peer, slot };
  });
  const chosenPeer = options.find(({ peer }) => peer.fingerprint === draft.connectFingerprint);
  const edited = remote?.settings.computers.find(item => item.deviceId === draft.deviceId);
  const pending = busy || saving;
  const valid = isDeviceLabel(draft.name) && !!(draft.rustdeskId || draft.connectFingerprint);

  function submit(event: FormEvent<HTMLFormElement>, close: (after?: () => void) => void) {
    event.preventDefault();
    if (pending || !valid) return;
    setSaving(true);
    setError('');
    void save({
      deviceId: draft.deviceId, name: draft.name.trim(), kind: draft.kind,
      rustdeskId: draft.rustdeskId?.replace(/\s/g, '').replace(/^0+/, '') ?? null,
      connectFingerprint: draft.connectFingerprint,
    }).then(() => close(() => onSaved(draft.deviceId)))
      .catch(cause => setError(typeof cause === 'string' ? maskedText(cause) : 'Não foi possível salvar o computador.'))
      .finally(() => setSaving(false));
  }

  return <Dialog title={draft.deviceId ? 'Editar computador' : 'Adicionar computador'} busy={pending} onCancel={onClose}
    className="computer-dialog" description="O nome aparece no SYNC. Use um nome como “PC Gamer”, sem dados de conexão.">
    {close => <form className="device-settings" onSubmit={event => submit(event, close)}>
      <SensitiveInput kind="name" label="Nome de exibição" required maxLength={60}
        disabled={pending} value={draft.name} onChange={name => setDraft({ ...draft, name })} />
      {draft.name && !isDeviceLabel(draft.name) && <small>Escolha um nome próprio para o cartão.</small>}
      <div className="computer-dialog-row">
        <label>Tipo
          <select value={draft.kind ?? ''} disabled={pending}
            onChange={event => setDraft({ ...draft, kind: setups.find(setup => setup.id === event.target.value)?.id ?? null })}>
            <option value="">Não informado</option>
            {setups.map(setup => <option key={setup.id} value={setup.id}>{setup.label}</option>)}
          </select>
        </label>
        <label>Vínculo com o SYNC Connect
          <select value={chosenPeer?.slot ?? (draft.connectFingerprint ? 'saved' : '')} disabled={pending}
            onChange={event => setDraft({ ...draft, connectFingerprint: event.target.value === '' ? null
              : options.find(option => option.slot === event.target.value)?.peer.fingerprint ?? draft.connectFingerprint })}>
            <option value="">Sem vínculo</option>
            {!chosenPeer && draft.connectFingerprint && <option value="saved">Pareamento anterior</option>}
            {options.map(({ peer, slot }) => <option key={peer.deviceId} value={slot}>Connect {slot.slice(5)}</option>)}
          </select>
        </label>
      </div>
      {chosenPeer && <small>Nome anunciado <SensitiveValue kind="name" label="Nome anunciado" value={chosenPeer.peer.name} /></small>}
      <SensitiveInput kind="rustdesk" label="ID RustDesk do outro computador (opcional com Connect)" inputMode="numeric"
        maxLength={24} disabled={pending} value={draft.rustdeskId ?? ''}
        onChange={rustdeskId => setDraft({ ...draft, rustdeskId: rustdeskId.trim() ? rustdeskId : null })} />
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="sync-dialog-actions">
        {edited && <button type="button" className="ui-button ui-button-danger computer-dialog-remove" disabled={pending}
          onClick={() => close(() => onRemove(edited))}>Remover cadastro</button>}
        <DialogDismiss className="ui-button" disabled={pending}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={pending || !valid}>
          {saving ? 'Salvando…' : 'Salvar'}</button>
      </div>
    </form>}
  </Dialog>;
}
