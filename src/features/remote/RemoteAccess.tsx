import { useId, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { macTitlebar } from '../../platform/window';
import { formatDateTime } from '../memory/time';
import { remoteApi, remoteError, type Overview, type Permission, type RemotePeer, type SessionRecord } from './api';
import { askedText, failuresText, guardText, passwordProblem, recordText, stopKeys, unattendedChoices, unattendedText } from './text';
import { useRemote } from './useRemote';
import './remote.css';

function useWork() {
  const { accept, refresh } = useRemote();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function perform(work: () => Promise<Overview>) {
    setBusy(true);
    setError('');
    try { accept(await work()); return true; }
    catch (cause) { setError(remoteError(cause)); refresh(); return false; }
    finally { setBusy(false); }
  }
  return { busy, error, perform };
}

function Setting({ title, help, checked, disabled, onToggle }: {
  title: string; help: string; checked: boolean; disabled: boolean; onToggle: () => void;
}) {
  const id = useId();
  return <div className="setting-row">
    <div><strong id={id}>{title}</strong><p id={id + '-help'}>{help}</p></div>
    <button type="button" className="switch" role="switch" aria-checked={checked} aria-labelledby={id} aria-describedby={id + '-help'}
      disabled={disabled} onClick={onToggle}><span /></button>
  </div>;
}

function History({ sessions, named }: { sessions: SessionRecord[]; named?: boolean }) {
  if (!sessions.length) return null;
  return <details>
    <summary>Sessões neste computador ({sessions.length.toLocaleString('pt-BR')})</summary>
    <ul className="remote-history">{sessions.slice(0, 30).map(record => <li key={record.id}>
      <span>{formatDateTime(record.startedAtUtcMs)}{named && <> · <SensitiveValue kind="name" label="Computador que acessou" value={record.name} /></>}</span>
      <small>{recordText(record)}</small>
    </li>)}</ul>
  </details>;
}

/** Falta de permissão do sistema, com o caminho para resolver. */
function SystemPermissions({ native, control, busy, perform }: {
  native: Overview['native']; control: boolean; busy: boolean; perform: (work: () => Promise<Overview>) => Promise<boolean>;
}) {
  if (!native.supported) return <p className="control-feedback" role="status">Este sistema não consegue mostrar a tela pelo SYNC. No Mac, é preciso o macOS 13 ou mais novo.</p>;
  const missing = [
    ...(native.screen ? [] : [['screen', 'Gravação de Tela', 'O macOS pede esta permissão para qualquer programa que mostre a sua tela a outra pessoa. O SYNC só a usa durante uma sessão. Depois de permitir, reabra o SYNC.']] as const),
    ...(native.input || !control ? [] : [['input', 'Acessibilidade', 'O macOS pede esta permissão para um programa mover o mouse e digitar. Sem ela, os outros computadores só veem a tela.']] as const),
  ];
  return missing.map(([key, title, why]) => <div className="remote-permission" key={key}>
    <div><strong>Falta permitir: {title}</strong><p>{why}</p></div>
    <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(() => remoteApi.askSystem(key))}>Permitir no macOS</button>
  </div>);
}

function PasswordDialog({ peer, label, guarded, dismiss, saved }: {
  peer: RemotePeer; label: string; guarded: boolean; dismiss: () => void; saved: () => void;
}) {
  const { busy, error, perform } = useWork();
  const id = useId();
  const [choice, setChoice] = useState<string>('always');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const problem = passwordProblem(password, again);
  return <Dialog title={peer.unattended ? 'Trocar a senha' : 'Entrar com senha'} onCancel={dismiss} busy={busy}
    description={`Com esta senha, ${label} poderá abrir a tela deste computador sem ninguém aqui para aceitar, com o que estiver ligado acima.`}>
    {close => <form onSubmit={event => {
      event.preventDefault();
      if (busy || problem) return;
      void perform(() => remoteApi.unattended(peer.fingerprint, choice === 'always' ? { kind: 'always', password }
        : { kind: 'for', hours: Number(choice), password })).then(done => { if (done) close(saved); });
    }}>
      <label className="remote-choice">Crie uma senha
        <input type="password" autoComplete="new-password" autoFocus maxLength={256} value={password} disabled={busy}
          aria-describedby={id} onChange={event => setPassword(event.target.value)} /></label>
      <label className="remote-choice">Repita a senha
        <input type="password" autoComplete="new-password" maxLength={256} value={again} disabled={busy}
          aria-describedby={id} onChange={event => setAgain(event.target.value)} /></label>
      <p id={id} className="remote-note" role="status">{problem || 'Tudo certo. Guarde esta senha: o SYNC não consegue mostrá-la depois.'}</p>
      <label className="remote-choice">Por quanto tempo
        <select value={choice} onChange={event => setChoice(event.target.value)}>
          {unattendedChoices.map(([value, text]) => <option key={value} value={value}>{text}</option>)}
        </select></label>
      <p className="remote-note">Só {label} pode usar esta senha, digitando a cada acesso. O computador precisa ficar ligado, com o SYNC aberto e a tela desbloqueada. O aviso na tela e o atalho para encerrar continuam aparecendo.</p>
      {guarded && <p className="remote-note">A senha nova desliga Tela de login e avisos do Windows. Em seguida, o SYNC pede para ligar de novo.</p>}
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy || Boolean(problem)}>{busy ? 'Salvando…' : 'Salvar senha'}</button>
      </div>
    </form>}
  </Dialog>;
}

/** Explica o que muda antes de o Windows pedir a permissão de administrador. */
function GuardDialog({ peer, label, update, dismiss }: { peer: RemotePeer; label: string; update: boolean; dismiss: () => void }) {
  const { busy, error, perform } = useWork();
  return <Dialog title={update ? 'Atualizar o serviço' : 'Tela de login e avisos do Windows'} onCancel={dismiss} busy={busy}
    description={`Com a senha que você criou, ${label} poderá usar este computador com a tela bloqueada, antes de alguém entrar no Windows e durante os avisos de Sim ou Não.`}>
    {close => <>
      <ul className="remote-points">
        <li>O SYNC instala um serviço do Windows, que abre junto com o computador. O Windows vai pedir a permissão de administrador.</li>
        <li>Quem tiver a senha vê o que estiver na tela, inclusive em outras contas deste computador. Para desbloquear, ainda precisa da senha ou do PIN do Windows.</li>
        <li>{peer.permission.control ? 'Com Controlar ligado, também pode responder Sim a um aviso do Windows.' : 'Com Controlar desligado, só pode ver.'}</li>
        <li>Nessas telas, uma faixa no alto mostra que alguém está vendo. Clicar nela encerra a sessão.</li>
      </ul>
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="button" className="ui-button ui-button-primary" disabled={busy}
          onClick={() => void perform(() => remoteApi.guard(peer.fingerprint, true)).then(done => { if (done) close(dismiss); })}>
          {busy ? 'Esperando o Windows…' : 'Continuar'}</button>
      </div>
    </>}
  </Dialog>;
}

/** O que um par pode fazer com a tela daqui. */
export function RemotePeerAccess({ fingerprint, label }: { fingerprint: string; label: string }) {
  const { overview } = useRemote();
  const { busy, error, perform } = useWork();
  const id = useId();
  const guardId = useId();
  const [asking, setAsking] = useState(false);
  const [guarding, setGuarding] = useState(false);
  const peer = overview?.peers.find(item => item.fingerprint === fingerprint);
  if (!overview || !peer) return <p className="motion-loading" role="status">Consultando as permissões…</p>;
  const { permission } = peer;
  const { guard } = overview;
  const guarded = guard?.peers.find(item => item.fingerprint === fingerprint);
  const failures = failuresText(peer, formatDateTime);
  // O serviço só recebe mais acesso com um administrador. Sem isto, ele mostraria a tela de login sem aceitar o mouse.
  const allow = (change: Partial<Permission>) => void perform(() => remoteApi.allow(fingerprint, { ...permission, ...change }))
    .then(done => { if (done && guarded && Object.values(change).some(Boolean)) setGuarding(true); });
  return <>
    <p className="hub-empty">O que {label} pode fazer neste computador. Tudo começa desligado, e cada pedido espera alguém aceitar aqui ou a senha que você criar.</p>
    {overview.experimental && <p className="control-feedback" role="status">Experimental: mostrar a tela de um Windows ainda não foi conferido em um computador real.</p>}
    <div>
      <Setting title="Ver esta tela" help="Mostrar a tela deste computador durante uma sessão." checked={permission.view}
        disabled={busy || (!permission.view && !overview.native.supported)} onToggle={() => allow({ view: !permission.view })} />
      {permission.view && <>
        <Setting title="Controlar" help="Usar o mouse e o teclado daqui." checked={permission.control} disabled={busy}
          onToggle={() => allow({ control: !permission.control })} />
        <Setting title="Ouvir" help="Receber o som que toca aqui." checked={permission.audio} disabled={busy}
          onToggle={() => allow({ audio: !permission.audio })} />
        <div className="setting-row">
          <div><strong id={id}>Entrar com senha</strong>
            <p id={id + '-help'} role="status">{unattendedText(peer, formatDateTime)}</p>
            {failures && <p className="control-feedback" role="status">{failures}</p>}
            {peer.unattended && <button type="button" className="ui-button remote-change" disabled={busy} onClick={() => setAsking(true)}>Trocar a senha</button>}</div>
          <button type="button" className="switch" role="switch" aria-checked={peer.unattended} aria-labelledby={id} aria-describedby={id + '-help'}
            disabled={busy} onClick={() => peer.unattended ? void perform(() => remoteApi.unattended(fingerprint, { kind: 'off' })) : setAsking(true)}><span /></button>
        </div>
        {guard && peer.unattended && <div className="setting-row">
          <div><strong id={guardId}>Tela de login e avisos do Windows</strong>
            <p id={guardId + '-help'} role="status">{guardText(guard, fingerprint)}</p>
            {guarded && (guard.outdated || !guarded.current) && <button type="button" className="ui-button remote-change" disabled={busy}
              onClick={() => setGuarding(true)}>Atualizar o serviço</button>}</div>
          <button type="button" className="switch" role="switch" aria-checked={Boolean(guarded)} aria-labelledby={guardId} aria-describedby={guardId + '-help'}
            disabled={busy} onClick={() => guarded ? void perform(() => remoteApi.guard(fingerprint, false)) : setGuarding(true)}><span /></button>
        </div>}
      </>}
    </div>
    {permission.view && <SystemPermissions native={overview.native} control={permission.control} busy={busy} perform={perform} />}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="hub-disclosures"><History sessions={overview.sessions.filter(item => item.fingerprint === fingerprint)} /></div>
    {asking && <PasswordDialog peer={peer} label={label} guarded={Boolean(guarded)} dismiss={() => setAsking(false)}
      saved={() => { setAsking(false); if (guarded) setGuarding(true); }} />}
    {guarding && <GuardDialog peer={peer} label={label} update={Boolean(guarded)} dismiss={() => setGuarding(false)} />}
  </>;
}

/** Sessão aberta agora na tela daqui. */
export function ActiveSession({ nameOf }: { nameOf: (fingerprint: string) => string }) {
  const { overview } = useRemote();
  const [error, setError] = useState('');
  const active = overview?.active;
  if (!active) return null;
  return <div className="remote-active" role="status">
    <div><strong>{nameOf(active.fingerprint)} está nesta tela</strong>
      <p>Pode {askedText(active)}. Desde {formatDateTime(active.startedAtUtcMs)}.
        {overview.stopLetter && <> Atalho para encerrar: {stopKeys(overview.stopLetter, macTitlebar)}.</>}</p>
      {error && <p role="alert">{error}</p>}</div>
    <button type="button" className="ui-button ui-button-danger" onClick={() => {
      setError('');
      void remoteApi.stop().catch(cause => setError(remoteError(cause)));
    }}>Encerrar agora</button>
  </div>;
}

/** Resumo em Este computador: quem pode ver, o que falta permitir e o registro. */
export function RemoteLocalAccess({ nameOf }: { nameOf: (fingerprint: string) => string }) {
  const { overview } = useRemote();
  const { busy, error, perform } = useWork();
  if (!overview) return <p className="motion-loading" role="status">Consultando o acesso remoto…</p>;
  const allowed = overview.peers.filter(peer => peer.permission.view);
  return <>
    <ActiveSession nameOf={nameOf} />
    <p className="hub-empty">{allowed.length ? `Podem pedir para ver: ${allowed.map(peer => nameOf(peer.fingerprint)
      + (peer.unattended ? ' (com senha)' : '')).join(', ')}.`
      : 'Nenhum computador pode ver a sua tela. Para permitir, escolha um computador na lista.'}</p>
    {(allowed.length > 0 || !overview.native.supported) && <SystemPermissions native={overview.native}
      control={allowed.some(peer => peer.permission.control)} busy={busy} perform={perform} />}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    <div className="hub-disclosures"><History sessions={overview.sessions} named /></div>
  </>;
}
