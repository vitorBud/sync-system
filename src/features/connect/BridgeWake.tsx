import { useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { rustdeskConfigured } from '../../core/connectivity';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { connectApi, type BridgeAvailability, type Peer, type WakeReceipt } from './api';
import { useConnect } from './useConnect';

const availabilityText: Record<BridgeAvailability, string> = {
  ready: 'Bridge disponível e autorizado para este destino.',
  denied: 'Ative o Bridge no computador de casa e conceda permissão para este destino.',
  noLocalLink: 'O Bridge não encontrou a rede local do destino. Confira o broadcast cadastrado.',
  ambiguousLink: 'O Bridge está na rede do destino por cabo e Wi-Fi ao mesmo tempo. No computador de casa, escolha a placa de rede em SYNC Bridge.',
};
const wakeText: Record<WakeReceipt['outcome'], string> = {
  sent: 'O Bridge recebeu a solicitação e enviou o pacote. Aguardando o Connect do destino…',
  denied: 'O Bridge recusou: ele está desativado ou este computador não tem permissão para este destino. Confira em SYNC Bridge, no computador de casa.',
  ambiguousLink: 'O pacote não foi enviado: o Bridge está na rede do destino por cabo e Wi-Fi ao mesmo tempo. No computador de casa, escolha a placa de rede em SYNC Bridge.',
  clockSkew: 'O pacote não foi enviado: os relógios dos dois computadores estão diferentes. Ative a data e hora automáticas nos dois e tente de novo.',
  noLocalLink: 'O Bridge recebeu a solicitação, mas está sem acesso à rede local do destino.',
  duplicate: 'O Bridge já recebeu esta solicitação.',
  rateLimited: 'O Bridge limitou as tentativas. Aguarde um minuto antes de repetir.',
  failed: 'O Bridge recebeu a solicitação, mas o envio falhou.',
  unconfirmed: 'O Bridge recebeu a solicitação. O envio do pacote ficou sem confirmação.',
};

/** O Bridge depende de outro computador pareado que esteja na rede do destino. */
export function bridgeAvailable(status: { active: boolean; peers: readonly Peer[] } | undefined) {
  return !!status?.active && status.peers.length >= 2;
}

export function BridgeWakeButton({ peer }: { peer: Peer }) {
  const { status } = useConnect();
  const [open, setOpen] = useState(false);
  if (!bridgeAvailable(status)) return null;
  return <>
    <button type="button" className="ui-button" onClick={() => setOpen(true)}>Despertar com Bridge</button>
    {open && <BridgeWake target={peer} dismiss={() => setOpen(false)} />}
  </>;
}

export function BridgeWake({ target, dismiss }: { target: Peer; dismiss: () => void }) {
  const { status } = useConnect();
  const { remote, attempts, connect, busy: remoteBusy } = useRemoteComputers();
  const candidate = remote?.settings.computers.find(item => item.connectFingerprint === target.fingerprint);
  const accessId = remote?.clientInstalled && rustdeskConfigured(candidate, remote.localId) ? candidate?.deviceId : undefined;
  const relays = status?.peers.filter(peer => peer.fingerprint !== target.fingerprint && peer.state === 'online' && peer.operationsReady !== false) ?? [];
  const [relay, setRelay] = useState(relays[0]?.fingerprint ?? '');
  const availableRelay = relays.some(peer => peer.fingerprint === relay);
  const [availability, setAvailability] = useState<BridgeAvailability>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [pending, setPending] = useState<{ since: number; access?: string }>();
  const [openedAccess, setOpenedAccess] = useState<string>();
  const [sent, setSent] = useState(false);
  const operation = useRef(0);
  const accessStarted = useRef(false);
  const livePeer = status?.peers.find(peer => peer.fingerprint === target.fingerprint);
  useEffect(() => () => { operation.current += 1; }, []);

  useEffect(() => {
    if (!pending) return;
    const check = () => { void connectApi.checkNow(target.fingerprint).catch(() => {}); };
    check();
    const interval = window.setInterval(check, 4000);
    const deadline = window.setTimeout(() => {
      setPending(undefined);
      setMessage('O pacote foi enviado, mas o destino ainda não respondeu ao SYNC.');
    }, 90_000);
    return () => { window.clearInterval(interval); window.clearTimeout(deadline); };
  }, [pending, target.fingerprint]);

  useEffect(() => {
    if (!pending || livePeer?.state !== 'online' || (livePeer.lastSeenAtUtcMs ?? 0) < pending.since) return;
    setPending(undefined);
    setSent(false);
    setMessage('O destino respondeu ao SYNC Connect.');
    if (pending.access && pending.access === accessId && !accessStarted.current) {
      accessStarted.current = true;
      if (remoteBusy) setMessage('O destino respondeu. Aguarde a ação atual e abra o RustDesk em Dispositivos.');
      else {
        setOpenedAccess(pending.access);
        void connect(pending.access).catch(() => setMessage('O destino respondeu. Não foi possível abrir o RustDesk.'));
      }
    }
  }, [pending, livePeer, accessId, remoteBusy, connect]);

  async function request(wake: boolean, openAfter = false) {
    if (busy || pending || !availableRelay) return;
    const run = ++operation.current;
    setBusy(true);
    setMessage('');
    setOpenedAccess(undefined);
    setSent(false);
    accessStarted.current = false;
    try {
      if (!wake) {
        const checked = await connectApi.checkBridge(relay, target.fingerprint);
        if (operation.current !== run) return;
        setAvailability(checked);
        setMessage(availabilityText[checked]);
      } else {
        const receipt = await connectApi.requestWake(relay, target.fingerprint);
        if (operation.current !== run) return;
        setMessage(wakeText[receipt.outcome]);
        if (receipt.received && receipt.outcome === 'sent') {
          setSent(true);
          setPending({ since: Date.now(), access: openAfter ? accessId : undefined });
        }
      }
    } catch {
      if (operation.current === run) {
        setAvailability(undefined);
        setMessage('Sem resposta confirmada do Bridge. Confira se ele está ligado, atualizado e acessível.');
      }
    } finally {
      if (operation.current === run) setBusy(false);
    }
  }

  return <Dialog title="Despertar com Bridge" description="Escolha um computador ligado na rede do destino."
    animateDismiss={!pending && !busy} onCancel={() => { operation.current += 1; dismiss(); }}>
    <p>Destino <SensitiveValue kind="name" label="Nome do destino do despertar" value={target.name} /></p>
    {relays.length === 0 && <p>Nenhum outro computador pareado respondeu ao Connect.</p>}
    {relays.length > 0 && <fieldset className="connect-choices" disabled={busy || !!pending}>
      <legend>Computador que enviará o pacote</legend>
      {relays.map((peer, index) => <div key={peer.deviceId} className="connect-choice">
        <label className="check-label"><input type="radio" name="bridge-computer" checked={peer.fingerprint === relay}
          onChange={() => { setRelay(peer.fingerprint); setAvailability(undefined); setMessage(''); }} />Computador {index + 1}</label>
        <SensitiveValue kind="name" label="Nome do computador Bridge" value={peer.name} />
      </div>)}
    </fieldset>}
    <div className="sync-dialog-actions">
      <DialogDismiss className="ui-button">{busy || pending ? 'Parar de acompanhar' : 'Fechar'}</DialogDismiss>
      <button className="ui-button" type="button" disabled={!availableRelay || busy || !!pending}
        onClick={() => void request(false)}>Verificar Bridge</button>
      {availability === 'ready' && <>
        <button className="ui-button ui-button-primary" type="button" disabled={!availableRelay || busy || !!pending}
          onClick={() => void request(true)}>Enviar despertar</button>
        {accessId && <button className="ui-button" type="button" disabled={!availableRelay || busy || !!pending || remoteBusy}
          onClick={() => void request(true, true)}>Ligar e acessar</button>}
      </>}
    </div>
    {busy && <p role="status" className="motion-loading">Aguardando resposta do Bridge…</p>}
    {message && <p role="status">{message}</p>}
    {sent && accessId && !openedAccess && <div className="connect-choice">
      <p>O SYNC só responde depois do login. Se o computador já ligou e está na tela de entrada, tente pelo RustDesk.</p>
      <button type="button" className="ui-button" disabled={remoteBusy} onClick={() => {
        accessStarted.current = true;
        setOpenedAccess(accessId);
        void connect(accessId).catch(() => setMessage('Não foi possível abrir o RustDesk.'));
      }}>Abrir o RustDesk agora</button>
    </div>}
    {openedAccess && attempts[openedAccess] && <p role="status">{attempts[openedAccess].message}</p>}
  </Dialog>;
}
