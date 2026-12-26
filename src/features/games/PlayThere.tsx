import { Dialog, DialogDismiss } from '../../components/Dialog';
import { DialogError } from '../../components/feedback';
import { Icon } from '../../components/layout/Icon';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { useRemote } from '../remote/useRemote';
import { gamesApi, type Trip } from './api';
import { stepStates, travelling, tripSteps } from './text';
import type { Perform } from './Games';

/** Desperta se for preciso, espera o outro computador responder e só então oferece o acesso remoto. */
export function PlayThere({ fingerprint, computer, trip, busy, perform, onTrip, onClose }: {
  fingerprint: string; computer: string; trip: Trip | undefined; busy: boolean; perform: Perform; onTrip: (trip: Trip | undefined) => void; onClose: () => void;
}) {
  const { overview, choose } = useRemote();
  const { remote, connect, attempts } = useRemoteComputers();
  const going = !!trip && travelling(trip);
  const native = overview?.peers.find(peer => peer.fingerprint === fingerprint)?.supported !== false;
  const registered = remote?.settings.computers.find(item => item.connectFingerprint === fingerprint && item.rustdeskId);
  const attempt = registered && attempts[registered.deviceId];
  const start = () => perform(async () => { onTrip(await gamesApi.playThere(fingerprint)); });
  const finish = () => perform(async () => { await gamesApi.endTrip(); onTrip(undefined); });
  // Sai da tela quando já acabou. O que está em andamento continua, com um aviso na Biblioteca.
  const leave = () => { if (trip && !going) void finish(); onClose(); };

  return <Dialog className="trip-dialog" title={`Jogar em ${computer}`} busy={busy} onCancel={leave}
    description={trip ? undefined : `O SYNC vê se ${computer} responde. Se não responder, envia um pedido para despertá-lo, espera a comunicação e oferece o acesso remoto. Lá, você abre o jogo.`}>
    {close => <>
      <DialogError />
      {trip && <ol className="trip-steps" aria-live="polite">
        {tripSteps(trip, computer).map(step => <li key={step.id} data-state={step.state} aria-current={step.state === 'now' ? 'step' : undefined}>
          <i aria-hidden="true" />
          <div><strong>{step.label}</strong><small className={step.state === 'now' && going ? 'motion-loading' : undefined}>{stepStates[step.state]}</small>{step.detail && <p>{step.detail}</p>}</div>
        </li>)}
      </ol>}
      {trip?.phase === 'ready' && !native && !registered && <p className="control-feedback" role="status">O SYNC de {computer} ainda não mostra a tela e não há RustDesk cadastrado para ele. Veja a tela de Dispositivos.</p>}
      {trip?.phase === 'ready' && !native && attempt && <p className="control-feedback" role="status">{attempt.message}</p>}
      <div className="sync-dialog-actions">
        {going ? <>
          <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(gamesApi.endTrip)}>Parar</button>
          <DialogDismiss className="ui-button" disabled={busy}>Continuar em segundo plano</DialogDismiss>
        </> : <>
          <DialogDismiss className="ui-button" disabled={busy}>{trip ? 'Fechar' : 'Cancelar'}</DialogDismiss>
          {!trip && <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => void start()}><Icon name="power" />Começar</button>}
          {trip && trip.phase !== 'ready' && <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => void start()}>Tentar de novo</button>}
          {trip?.phase === 'ready' && (native
            ? <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => close(() => { leave(); choose({ fingerprint, label: computer }); })}>Abrir o acesso remoto</button>
            : registered && <button type="button" className="ui-button ui-button-primary" disabled={busy || attempt?.state === 'starting'}
              onClick={() => void connect(registered.deviceId)}>Abrir pelo RustDesk</button>)}
        </>}
      </div>
    </>}
  </Dialog>;
}
