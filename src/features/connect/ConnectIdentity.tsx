import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { connectApi, connectError, type ConnectStatus } from './api';

/** Explica o que aconteceu com a identidade deste computador e o que dá para fazer. */
export function ConnectIdentity({ status, name, refresh }: { status: ConnectStatus; name: string; refresh: () => void }) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  if (status.identity === 'kept') return <div className="control-feedback" role="status">
    <p>A Memória deste computador foi recriada. O Connect manteve a identidade, e os pareamentos continuam valendo. Escolha de novo as pastas e os projetos que quer compartilhar.</p>
    <div className="device-actions"><button type="button" className="ui-button" disabled={busy} onClick={() => {
      setBusy(true);
      void connectApi.acknowledgeIdentity().catch(() => {}).finally(() => { setBusy(false); refresh(); });
    }}>Entendi</button></div>
  </div>;
  if (status.identity !== 'lost') return null;
  return <div className="control-feedback" role="alert">
    <p>A chave que identifica este computador no Connect não está mais disponível. Isso acontece quando a conta do sistema ou os dados do SYNC são recriados. Nenhum pareamento foi apagado.</p>
    <div className="device-actions"><button type="button" className="ui-button" onClick={() => { setError(''); setOpen(true); }}>Criar nova identidade</button></div>
    {open && <Dialog title="Criar nova identidade" busy={busy} onCancel={() => setOpen(false)}>
      {close => <>
        <p>Os outros computadores não reconhecem a chave nova. Os pareamentos, as permissões e as cópias recebidas deste computador saem, e você precisa parear de novo.</p>
        <p className="sync-dialog-description">Cadastros, RustDesk, despertar e Memória continuam iguais. Se você restaurou uma conta ou um disco há pouco, reinicie o computador antes: a chave pode voltar.</p>
        {error && <p className="control-feedback" role="alert">{error}</p>}
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy || !name.trim()} onClick={() => {
            setBusy(true);
            setError('');
            void connectApi.resetIdentity(name.trim())
              .then(() => close(() => setOpen(false)))
              .catch(cause => setError(connectError(cause)))
              .finally(() => { setBusy(false); refresh(); });
          }}>{busy ? 'Criando…' : 'Criar e remover pareamentos'}</button>
        </div>
      </>}
    </Dialog>}
  </div>;
}
