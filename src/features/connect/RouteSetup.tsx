import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { connectApi, connectError, routeTestText, type Peer, type RouteOffer } from './api';

/** Endereços deste computador em redes privadas, com uma porta livre já escolhida. */
function useOwnAddress() {
  const [found, setFound] = useState<string[]>();
  const [chosen, setChosen] = useState('');
  const [problem, setProblem] = useState('');
  const load = useCallback(() => {
    setProblem('');
    connectApi.routeSuggestions()
      .then(list => { setFound(list); setChosen(current => list.includes(current) ? current : list[0] ?? ''); })
      .catch(cause => { setFound([]); setProblem(connectError(cause)); });
  }, []);
  useEffect(load, [load]);
  return { found, chosen, setChosen, load, problem };
}

function OwnAddress({ own, disabled }: { own: ReturnType<typeof useOwnAddress>; disabled: boolean }) {
  if (!own.found) return <p role="status" className="motion-loading">Procurando a rede privada deste computador…</p>;
  if (!own.found.length) return <>
    <p>{own.problem || 'Nenhuma rede privada está ativa aqui. Abra o aplicativo da sua VPN, como Tailscale ou WireGuard, conecte e procure de novo.'}</p>
    <button type="button" className="ui-button" disabled={disabled} onClick={own.load}>Procurar de novo</button>
  </>;
  return <fieldset className="connect-choices" disabled={disabled}>
    <legend>Endereço deste computador na rede privada</legend>
    {own.found.map((endpoint, index) => <div key={endpoint} className="connect-choice">
      <label className="check-label"><input type="radio" name="own-route" checked={endpoint === own.chosen}
        onChange={() => own.setChosen(endpoint)} />Rede privada {index + 1}</label>
      <SensitiveValue kind="endpoint" label={`Endereço na rede privada ${index + 1}`} value={endpoint} />
    </div>)}
  </fieldset>;
}

const pause = (ms: number) => new Promise(resolve => { window.setTimeout(resolve, ms); });

export function RouteSetup({ peer, dismiss }: { peer: Peer; dismiss: () => void }) {
  const own = useOwnAddress();
  const [step, setStep] = useState<'choose' | 'waiting' | 'testing' | 'done'>('choose');
  const [message, setMessage] = useState('');
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  const together = peer.state === 'online' && peer.route === 'local';
  const working = step === 'waiting' || step === 'testing';

  async function start() {
    setStep('waiting');
    setMessage('');
    try {
      if (!await connectApi.offerRoute(peer.fingerprint, own.chosen)) {
        if (alive.current) { setStep('choose'); setMessage('O outro computador não aceitou a configuração, ou o prazo terminou. Nada foi alterado.'); }
        return;
      }
      if (alive.current) setStep('testing');
      // Cada lado leva alguns segundos para começar a receber no endereço novo.
      let result = await connectApi.testRoute(peer.fingerprint);
      for (let tries = 0; tries < 4 && result !== 'ready' && alive.current; tries++) {
        await pause(2500);
        result = await connectApi.testRoute(peer.fingerprint);
      }
      if (alive.current) { setStep('done'); setMessage(routeTestText[result]); }
    } catch (cause) {
      if (alive.current) { setStep('choose'); setMessage(connectError(cause)); }
    }
  }

  return <Dialog title="Usar fora de casa" onCancel={dismiss}
    description="Os dois computadores trocam o endereço da rede privada entre si. Pareamento e permissões não mudam.">
    <p>Outro computador <SensitiveValue kind="name" label="Nome do outro computador" value={peer.name} /></p>
    {step !== 'done' && <OwnAddress own={own} disabled={working} />}
    {!together && step === 'choose' && <p role="status">Para trocar os endereços, conecte os dois computadores à mesma rede local. Longe dela, use o preenchimento manual.</p>}
    {step === 'waiting' && <p role="status" className="motion-loading">Aceite o pedido no outro computador. Ele vale por cerca de 1 minuto.</p>}
    {step === 'testing' && <p role="status" className="motion-loading">Endereços trocados. Testando a rota privada…</p>}
    {message && <p role="status">{message}</p>}
    <div className="sync-dialog-actions">
      <DialogDismiss className="ui-button">Fechar</DialogDismiss>
      {step !== 'done' && <button type="button" className="ui-button ui-button-primary"
        disabled={working || !together || !own.chosen} onClick={() => void start()}>Pedir ao outro computador</button>}
    </div>
  </Dialog>;
}

export function RouteAnswer({ offer, dismiss }: { offer: RouteOffer; dismiss: () => void }) {
  const own = useOwnAddress();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  return <Dialog title="Usar fora de casa" busy={busy} onCancel={dismiss}
    description="Os dois computadores passam a se encontrar também pela rede privada. Pareamento e permissões não mudam.">
    {close => <>
      <p>Pedido de <SensitiveValue kind="name" label="Computador que pediu a rota" value={offer.peerName} /></p>
      <OwnAddress own={own} disabled={busy} />
      {message && <p role="alert">{message}</p>}
      <div className="sync-dialog-actions">
        {[false, true].map(accept => <button key={String(accept)} type="button" disabled={busy || (accept && !own.chosen)}
          className={`ui-button${accept ? ' ui-button-primary' : ''}`} onClick={async () => {
            setBusy(true);
            setMessage('');
            try {
              if (await connectApi.answerRoute(offer.id, accept ? own.chosen : null)) close(dismiss);
              else setMessage('O pedido terminou. Inicie de novo no outro computador.');
            } catch (cause) { setMessage(connectError(cause)); }
            finally { setBusy(false); }
          }}>{accept ? 'Aceitar e trocar endereços' : 'Recusar'}</button>)}
      </div>
    </>}
  </Dialog>;
}
