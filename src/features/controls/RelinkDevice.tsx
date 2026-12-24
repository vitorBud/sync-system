import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { deviceLabel, type RemoteDevice } from '../../core/connectivity';
import type { Peer } from '../connect/api';
import { useConnect } from '../connect/useConnect';
import type { RemoteComputer } from './api';
import { useRemoteComputers } from './useRemoteComputers';

/**
 * Um pareamento novo pode ser de um computador que já tem cadastro. `known` vem do Connect,
 * que viu a mesma instalação com outra chave. Sem essa evidência, a pessoa escolhe.
 */
export function RelinkDevice({ peer, known, candidates }: {
  peer: Peer; known?: RemoteComputer; candidates: readonly RemoteDevice[];
}) {
  const { relink, busy } = useRemoteComputers();
  const { refresh } = useConnect();
  const [open, setOpen] = useState(false);
  const [chosen, setChosen] = useState('');
  const [error, setError] = useState('');
  const target = known?.deviceId ?? chosen;
  if (!known && !candidates.length) return null;

  return <div className="hub-relink" data-known={!!known || undefined}>
    <p>{known ? <><strong>Este computador foi pareado de novo com outra chave.</strong> Confirme para voltar a usar este cadastro com o Connect.</>
      : 'Já existe um cadastro para este computador?'}</p>
    <button type="button" className={known ? 'ui-button ui-button-primary' : 'ui-button'} onClick={() => { setError(''); setOpen(true); }}>
      {known ? 'Revisar e vincular' : 'Vincular a um cadastro'}</button>
    {open && <Dialog title="Vincular a um cadastro" busy={busy} onCancel={() => setOpen(false)}>
      {close => <>
        {known ? <p>O novo pareamento passa a fazer parte de <strong>{deviceLabel(known.name)}</strong>.</p>
          : <label className="recovery-choice"><span>Cadastro</span>
            <select className="orb-motion-select" value={chosen} disabled={busy} onChange={event => setChosen(event.target.value)}>
              <option value="">Escolha o computador</option>
              {candidates.map(device => <option key={device.id} value={device.id}>{device.label}</option>)}
            </select>
          </label>}
        <p className="sync-dialog-description">Nome, tipo, RustDesk e despertar continuam iguais. O pareamento antigo sai, e as permissões dele não passam para o novo: escolha de novo o que compartilhar e refaça o Bridge, se usar.</p>
        {error && <p className="control-feedback" role="alert">{error}</p>}
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-primary" disabled={busy || !target} onClick={() => {
            setError('');
            void relink(target, peer.fingerprint)
              .then(() => close(() => setOpen(false)))
              .catch(cause => setError(typeof cause === 'string' ? maskedText(cause) : 'Não foi possível vincular agora.'))
              .finally(refresh);
          }}>{busy ? 'Vinculando…' : 'Vincular'}</button>
        </div>
      </>}
    </Dialog>}
  </div>;
}
