import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { projectDevices, routeLabel } from '../../core/connectivity';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { native } from '../../platform/window';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { connectApi, connectError } from './api';
import { queuedText } from './transferText';
import { useConnect } from './useConnect';

/** O backend guarda os caminhos. Aqui só chegam a quantidade e o código do gesto. */
type Drop = { phase: 'over'; count: number } | { phase: 'left' } | { phase: 'dropped'; ticket: string; count: number };

/** Soltar arquivos na janela, em qualquer tela, e escolher para qual computador enviar. */
export function DropSend() {
  const { status, refresh } = useConnect();
  const { remote } = useRemoteComputers();
  const [over, setOver] = useState(false);
  const [drop, setDrop] = useState<{ ticket: string; count: number }>();
  const [chosen, setChosen] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean }>();

  useEffect(() => {
    if (!native) return;
    let active = true;
    let dispose: (() => void) | undefined;
    void listen<Drop>('connect:drop', ({ payload }) => {
      setOver(payload.phase === 'over');
      if (payload.phase !== 'dropped') return;
      setFeedback(undefined);
      setChosen(undefined);
      setDrop({ ticket: payload.ticket, count: payload.count });
    }).then(unlisten => { if (active) dispose = unlisten; else unlisten(); }).catch(() => {});
    return () => { active = false; dispose?.(); };
  }, []);

  const devices = projectDevices(remote?.settings.computers ?? [], status?.peers ?? [])
    .filter(device => device.peer?.state === 'online' && device.peer.operationsReady !== false);
  const target = devices.find(device => device.id === chosen) ?? (devices.length === 1 ? devices[0] : undefined);
  const sent = !!feedback && !feedback.error;

  async function send() {
    if (!drop || !target?.peer) return;
    setBusy(true);
    setFeedback(undefined);
    try { setFeedback({ text: queuedText(await connectApi.sendDropped(drop.ticket, target.peer.fingerprint)) }); }
    catch (cause) { setFeedback({ text: connectError(cause), error: true }); }
    finally { refresh(); setBusy(false); }
  }

  return <>
    {over && !drop && <div className="drop-hint" role="status">
      <span className="glass-surface glass-floating"><Icon name="send" />Solte para escolher o computador</span>
    </div>}
    {drop && <Dialog key={drop.ticket} title={drop.count === 1 ? 'Enviar 1 item' : `Enviar ${drop.count} itens`} busy={busy} onCancel={() => setDrop(undefined)}>
      {!sent && (devices.length ? <fieldset className="drop-targets" disabled={busy}>
        <legend>Para qual computador?</legend>
        {devices.map(device => <label key={device.id}>
          <input type="radio" name="drop-target" checked={device === target} onChange={() => setChosen(device.id)} />
          <span>{device.computer || !device.peer ? device.label
            : <SensitiveValue kind="name" label="Computador pareado" value={device.peer.name} />}</span>
          <small>{routeLabel(device.peer?.route) ?? 'Connect respondeu'}</small>
        </label>)}
      </fieldset> : <p className="sync-dialog-description">Nenhum computador pareado está respondendo agora. Abra o SYNC no outro computador e tente de novo.</p>)}
      {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>{sent || !devices.length ? 'Fechar' : 'Cancelar'}</DialogDismiss>
        {!sent && devices.length > 0 && <button type="button" className="ui-button ui-button-primary" disabled={busy || !target}
          onClick={() => void send()}>{busy ? 'Preparando…' : 'Enviar'}</button>}
      </div>
    </Dialog>}
  </>;
}
