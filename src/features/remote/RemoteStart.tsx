import { useId, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { stopKeys } from './text';
import type { Target } from './useRemote';

/** O que será pedido ao outro computador. */
export function RemoteStart({ target, acceptsPassword, start, dismiss }: {
  target: Target;
  /** Falso quando o SYNC de lá ainda não conhece a senha. `null` enquanto não se sabe. */
  acceptsPassword: boolean | null;
  start: (control: boolean, audio: boolean, password: string) => void; dismiss: () => void;
}) {
  const id = useId();
  const [control, setControl] = useState(true);
  const [audio, setAudio] = useState(false);
  const [password, setPassword] = useState('');
  const able = 'VideoDecoder' in window;
  return <Dialog title={`Ver a tela de ${target.label}`} onCancel={dismiss}
    description="O outro computador mostra um aviso durante toda a sessão e pode encerrar quando quiser.">
    {close => <form onSubmit={event => {
      event.preventDefault();
      if (able) close(() => start(control, audio, password));
    }}>
      <label className="remote-choice">Senha criada em {target.label}
        <input type="password" autoComplete="off" maxLength={256} value={password}
          disabled={!able || acceptsPassword === false} aria-describedby={id + 'password-help'} onChange={event => setPassword(event.target.value)} /></label>
      <p id={id + 'password-help'} className="remote-note">{acceptsPassword === false ? `O SYNC de ${target.label} é mais antigo. Atualize nele para usar uma senha. Por enquanto, alguém de lá precisa aceitar.`
        : 'Com a senha, você entra direto. Deixe vazio para alguém de lá aceitar em até 1 minuto.'}</p>
      {([['control', 'Controlar', 'Usar o mouse e o teclado de lá.', control, setControl],
        ['audio', 'Ouvir', 'Tocar aqui o som de lá.', audio, setAudio]] as const).map(([key, title, help, checked, choose]) =>
        <div className="setting-row" key={key}>
          <div><strong id={id + key}>{title}</strong><p id={id + key + '-help'}>{help}</p></div>
          <button type="button" className="switch" role="switch" aria-checked={checked} aria-labelledby={id + key}
            aria-describedby={id + key + '-help'} onClick={() => choose(!checked)}><span /></button>
        </div>)}
      {able ? <p className="remote-note">Você só recebe o que foi permitido lá.
        Lá, o atalho {stopKeys('X', false)} no Windows ou {stopKeys('X', true)} no Mac também encerra.</p>
        : <p className="control-feedback" role="alert">Este computador ainda não consegue mostrar a imagem. Atualize o sistema: no Mac,
          é preciso o macOS 13.3 ou mais novo.</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={!able}>{password ? 'Entrar com a senha' : 'Pedir acesso'}</button>
      </div>
    </form>}
  </Dialog>;
}
