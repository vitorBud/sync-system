import { useId, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { connectApi, connectError, internetText, peerInternetText, routeTestText, type ConnectStatus, type Peer } from './api';

type Operation = (operation: () => Promise<unknown>) => Promise<void>;

/** Mostra o que o servidor recebe e só liga depois do aceite. `peer` adota o servidor que ele já usa. */
function ServerDialog({ peer, dismiss, done }: { peer?: Peer; dismiss: () => void; done: () => void }) {
  const [server, setServer] = useState('');
  const [accepted, setAccepted] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const theirs = peer?.internet?.server;
  return <Dialog title="Conexão pela internet" busy={busy} onCancel={dismiss}
    description="Seus computadores pareados se encontram por um servidor de passagem seu, sem VPN. Quando dá, eles passam a falar direto um com o outro.">
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      if (busy || !accepted) return;
      setBusy(true);
      setMessage('');
      try {
        if (peer) await connectApi.usePeerServer(peer.fingerprint);
        else await connectApi.setInternetServer(server.trim());
        done();
        close(dismiss);
      } catch (cause) { setMessage(connectError(cause)); }
      finally { setBusy(false); }
    }}>
      {theirs ? <p>Servidor do outro computador <SensitiveValue kind="endpoint" label="Servidor do outro computador" value={theirs} /></p>
        : <SensitiveInput kind="endpoint" label="Endereço do seu servidor" value={server} onChange={setServer}
          placeholder="https://nome-do-seu-servidor" maxLength={200} disabled={busy} />}
      <div>
        <strong>O que esse servidor recebe</strong>
        <ul>
          <li>O endereço de internet dos seus computadores.</li>
          <li>Um identificador de cada um, criado só para isto.</li>
          <li>Quando eles conversam e quantos dados passam.</li>
        </ul>
        <strong>O que ele não recebe</strong>
        <ul>
          <li>Arquivos, textos, nomes ou códigos. Tudo passa cifrado, e só o outro computador abre.</li>
          <li>Permissão para entrar. O pareamento e as permissões continuam nos seus computadores.</li>
        </ul>
        <p>Os dois computadores também passam a conhecer o endereço de internet um do outro. O SYNC não abre portas no roteador.</p>
      </div>
      <label className="check-label"><input type="checkbox" checked={accepted} disabled={busy}
        onChange={event => setAccepted(event.target.checked)} />O servidor é meu ou de quem eu confio, e aceito que ele receba isso.</label>
      {message && <p role="alert">{message}</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
        <button className="ui-button ui-button-primary" disabled={busy || !accepted || (!peer && !server.trim())}>
          {busy ? 'Ligando…' : 'Aceitar e ligar'}</button>
      </div>
    </form>}
  </Dialog>;
}

export function InternetLocal({ status, busy, perform, refresh }: {
  status: ConnectStatus; busy: boolean; perform: Operation; refresh: () => void;
}) {
  const id = useId();
  const [setup, setSetup] = useState(false);
  const [copied, setCopied] = useState('');
  const net = status.internet;
  if (!net) return null;
  return <details className="connect-anywhere">
    <summary className="module-summary">Conexão pela internet{net.enabled ? '' : ' · Desligada'}</summary>
    <p>Liga seus computadores pareados de qualquer lugar, sem VPN, por um servidor de passagem seu. Depois, permita em cada computador.</p>
    {net.server ? <>
      <div className="setting-row">
        <div><strong id={id}>Usar a internet</strong><p id={id + '-help'} role="status">{internetText[net.state]}</p></div>
        <button type="button" className="switch" role="switch" aria-checked={net.enabled} aria-labelledby={id}
          aria-describedby={id + '-help'} disabled={busy}
          onClick={() => void perform(() => connectApi.enableInternet(!net.enabled))}><span /></button>
      </div>
      <p>Servidor <SensitiveValue kind="endpoint" label="Endereço do servidor de passagem" value={net.server} /></p>
      <div className="device-actions">
        <button type="button" className="ui-button" disabled={busy} onClick={() => setSetup(true)}>Trocar servidor</button>
        <button type="button" className="ui-button" disabled={busy}
          onClick={() => void perform(() => connectApi.forgetInternetServer())}>Esquecer servidor</button>
      </div>
    </> : <div className="device-actions">
      <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => setSetup(true)}>Configurar servidor</button>
    </div>}
    {net.id && <details className="connect-anywhere">
      <summary>Quem pode usar o servidor</summary>
      <p>Cole esta linha na configuração do servidor. Ela deixa passar só este computador e os que você permitiu aqui. Copie de novo quando permitir outro.</p>
      <div className="device-actions">
        <button type="button" className="ui-button" disabled={busy} onClick={async () => {
          try { await navigator.clipboard.writeText(await connectApi.internetAccessList()); setCopied('Linha copiada.'); }
          catch { setCopied('Não foi possível copiar. Mostre a linha e copie à mão.'); }
        }}>Copiar linha</button>
      </div>
      {copied && <p role="status">{copied}</p>}
      <SensitiveValue kind="identifier" label="Linha com os computadores permitidos" load={connectApi.internetAccessList}
        onReadError={() => setCopied('Não foi possível ler a linha. Tente de novo.')} />
    </details>}
    <p>Um computador desligado não responde por aqui. Para ligá-lo de longe, algo precisa ficar ligado em casa, como outro computador com o SYNC Bridge.</p>
    {setup && <ServerDialog dismiss={() => setSetup(false)} done={refresh} />}
  </details>;
}

export function InternetPeer({ peer, status, busy, perform, refresh }: {
  peer: Peer; status: ConnectStatus; busy: boolean; perform: Operation; refresh: () => void;
}) {
  const id = useId();
  const [adopting, setAdopting] = useState(false);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState('');
  const net = peer.internet;
  if (!net || !status.internet) return null;
  const adopt = !!net.server && net.server !== status.internet.server;
  async function test() {
    setTesting(true);
    setResult('');
    try { setResult(routeTestText[await connectApi.testRoute(peer.fingerprint, true)]); }
    catch (cause) { setResult(connectError(cause)); }
    finally { setTesting(false); }
  }
  return <>
    <div className="setting-row">
      <div><strong id={id}>Pela internet</strong><p id={id + '-help'} role="status">{peerInternetText(net, status.internet)}</p></div>
      <button type="button" className="switch" role="switch" aria-checked={net.allowed} aria-labelledby={id}
        aria-describedby={id + '-help'} disabled={busy}
        onClick={() => { setResult(''); void perform(() => connectApi.allowInternet(peer.fingerprint, !net.allowed)); }}><span /></button>
    </div>
    {(adopt || net.state === 'ready') && <div className="device-actions">
      {adopt && <button type="button" className="ui-button" disabled={busy} onClick={() => setAdopting(true)}>Usar o mesmo servidor</button>}
      {net.state === 'ready' && <button type="button" className="ui-button" disabled={busy || testing}
        onClick={() => void test()}>{testing ? 'Testando…' : 'Testar pela internet'}</button>}
    </div>}
    {result && <p role="status">{result}</p>}
    {adopting && <ServerDialog peer={peer} dismiss={() => setAdopting(false)} done={refresh} />}
  </>;
}
