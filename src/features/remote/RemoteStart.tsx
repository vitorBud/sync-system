import { useId, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { stopKeys } from './text';
import type { Target } from './useRemote';

/** O que será pedido ao outro computador. */
export function RemoteStart({ target, start, dismiss }: {
  target: Target; start: (control: boolean, audio: boolean) => void; dismiss: () => void;
}) {
  const id = useId();
  const [control, setControl] = useState(true);
  const [audio, setAudio] = useState(false);
  const able = 'VideoDecoder' in window;
  return <Dialog title={`Ver a tela de ${target.label}`} onCancel={dismiss}
    description="O outro computador mostra um aviso durante toda a sessão e pode encerrar quando quiser.">
    {close => <>
      {([['control', 'Controlar', 'Usar o mouse e o teclado de lá.', control, setControl],
        ['audio', 'Ouvir', 'Tocar aqui o som de lá.', audio, setAudio]] as const).map(([key, title, help, checked, choose]) =>
        <div className="setting-row" key={key}>
          <div><strong id={id + key}>{title}</strong><p id={id + key + '-help'}>{help}</p></div>
          <button type="button" className="switch" role="switch" aria-checked={checked} aria-labelledby={id + key}
            aria-describedby={id + key + '-help'} onClick={() => choose(!checked)}><span /></button>
        </div>)}
      {able ? <p className="remote-note">Você só recebe o que foi permitido lá. Se ninguém aceitar em 1 minuto, o pedido termina.
        Lá, o atalho {stopKeys('X', false)} no Windows ou {stopKeys('X', true)} no Mac também encerra.</p>
        : <p className="control-feedback" role="alert">Este computador ainda não consegue mostrar a imagem. Atualize o sistema: no Mac,
          é preciso o macOS 13.3 ou mais novo.</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
        <button type="button" className="ui-button ui-button-primary" disabled={!able}
          onClick={() => close(() => start(control, audio))}>Pedir acesso</button>
      </div>
    </>}
  </Dialog>;
}
