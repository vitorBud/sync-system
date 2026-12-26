import { useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { native } from '../../platform/window';
import { connectApi, connectError } from '../connect/api';
import { ConnectIdentity } from '../connect/ConnectIdentity';
import { ConnectPending } from '../connect/ConnectPending';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { memoryApi, memoryErrorMessage } from '../memory/api';
import { MemoryFolders } from '../memory/MemoryFolders';
import type { MemoryStatus } from '../memory/types';
import { readLocalSetup, saveLocalSetup, SetupPicker, useLocalSetup } from '../overview/LocalSetup';
import { LanguageSetting } from '../settings/LanguageSetting';
import { LoginItemSetting } from '../settings/Settings';
import { isNewInstallation, markSetupSeen, reopenAfterReload, reopened, setupSeen, steps, type StepId } from './setup';
import './setup.css';

/** Abre sozinha uma vez, numa instalação nova. Depois fica em Configurações e nos comandos. */
export function InitialSetup({ open, onOpen, onClose }: { open: boolean; onOpen: () => void; onClose: () => void }) {
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const checked = useRef(false);

  useEffect(() => { if (reopened()) onOpen(); }, [onOpen]);

  useEffect(() => {
    if (!native || checked.current || !status || !remote) return;
    checked.current = true;
    const known = {
      seen: setupSeen(), identified: !!readLocalSetup(), computers: remote.settings.computers.length,
      connectEnabled: status.enabled, connectName: status.localName, peers: status.peers.length, memoryEnabled: false,
    };
    if (!isNewInstallation(known)) return;
    // A Memória pode ainda estar abrindo. Sem a resposta dela, a tela não aparece sozinha.
    void (async () => {
      for (let attempt = 0; attempt < 20; attempt++) {
        const memory = await memoryApi.status();
        if (memory.database.state === 'available') {
          if (isNewInstallation({ ...known, memoryEnabled: memory.enabled }) && !document.querySelector('dialog[open]')) onOpen();
          return;
        }
        if (memory.database.state !== 'initializing') return;
        await new Promise(resolve => window.setTimeout(resolve, 500));
      }
    })().catch(() => {});
  }, [status, remote, onOpen]);

  return open ? <SetupDialog onClose={() => { markSetupSeen(); onClose(); }} /> : null;
}

function SetupDialog({ onClose }: { onClose: () => void }) {
  const [index, setIndex] = useState(0);
  const [name, setName] = useState<string>();
  const [skipped, setSkipped] = useState(true);
  const heading = useRef<HTMLHeadingElement>(null);
  const moved = useRef(false);
  const { status } = useConnect();
  const setup = useLocalSetup();
  const step = steps[index];
  const last = index === steps.length - 1;
  const chosenName = name ?? (status?.localName || setup?.label || '');

  useEffect(() => {
    if (moved.current) heading.current?.focus();
  }, [index]);

  function go(next: number) {
    hideSensitiveValues();
    moved.current = true;
    setSkipped(true);
    setIndex(next);
  }

  const done: Record<StepId, boolean> = {
    computer: !!setup, connect: !!status?.active, pairing: !!status?.peers.length, folders: !skipped, startup: true,
  };

  return <Dialog title="Configuração inicial" className="setup-dialog" onCancel={onClose}>
    {close => <>
      <ol className="setup-steps" aria-label="Passos">
        {steps.map((item, position) => <li key={item.id} aria-current={position === index ? 'step' : undefined}
          data-passed={position < index || undefined}><span className="setup-step-name">{item.title}</span></li>)}
      </ol>
      <section key={step.id} className="setup-step" aria-labelledby="setup-step-title">
        <p className="setup-count">Passo {index + 1} de {steps.length}</p>
        <h3 id="setup-step-title" ref={heading} tabIndex={-1}>{step.title}</h3>
        {step.id === 'computer' && <ComputerStep name={chosenName} onName={setName} locked={!!status?.active} />}
        {step.id === 'connect' && <ConnectStep name={chosenName} onName={setName} />}
        {step.id === 'pairing' && <PairingStep onBack={() => go(index - 1)} />}
        {step.id === 'folders' && <FoldersStep onReady={() => setSkipped(false)} />}
        {step.id === 'startup' && <div className="setup-startup">
          <LoginItemSetting />
          <p>Você muda qualquer escolha depois em Dispositivos, Memória e Configurações.</p>
        </div>}
      </section>
      <div className="sync-dialog-actions">
        {!last && <DialogDismiss className="ui-button setup-leave">Terminar depois</DialogDismiss>}
        {index > 0 && <button type="button" className="ui-button" onClick={() => go(index - 1)}>Voltar</button>}
        <button type="button" className={'ui-button' + (done[step.id] ? ' ui-button-primary' : '')}
          onClick={() => last ? close() : go(index + 1)}>{last ? 'Concluir' : done[step.id] ? 'Continuar' : 'Pular este passo'}</button>
      </div>
    </>}
  </Dialog>;
}

function ComputerStep({ name, onName, locked }: { name: string; onName: (name: string) => void; locked: boolean }) {
  const setup = useLocalSetup();
  return <>
    <LanguageSetting inSetup onChoose={reopenAfterReload} />
    <p>Escolha o tipo e o nome. O nome só aparece para outros computadores depois que você ativar o Connect.</p>
    <SetupPicker current={setup} onSelect={saveLocalSetup} />
    {locked ? <p>Nome em uso no Connect · <SensitiveValue kind="name" label="Nome deste computador" value={name} /></p>
      : <div className="device-settings"><SensitiveInput kind="name" label="Nome deste computador" maxLength={72} value={name} onChange={onName} /></div>}
  </>;
}

function ConnectStep({ name, onName }: { name: string; onName: (name: string) => void }) {
  const { status, error, refresh } = useConnect();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState('');

  async function enable() {
    setBusy(true);
    setProblem('');
    try { await connectApi.enable(name.trim(), true); }
    catch (cause) { setProblem(connectError(cause)); }
    finally { refresh(); setBusy(false); }
  }

  return <>
    <p>O Connect liga seus computadores entre si, sem servidor. Ele permite enviar arquivos, pesquisar o que você autorizar e pedir o despertar.</p>
    <p>Ativar não compartilha nada. Cada permissão é escolhida por computador, depois do pareamento.</p>
    {!status && <p className={error ? 'control-feedback' : 'motion-loading'} role={error ? 'alert' : 'status'}>{error ?? 'Consultando o Connect…'}</p>}
    {status && <ConnectIdentity status={status} name={name} refresh={refresh} />}
    {status?.active ? <p role="status"><strong>Connect ativo.</strong> Este computador já pode ser encontrado na sua rede.</p>
      : status && status.identity !== 'lost' && <form className="device-settings" onSubmit={event => { event.preventDefault(); void enable(); }}>
        <SensitiveInput kind="name" label="Nome deste computador" required maxLength={72} value={name} onChange={onName} />
        <button className="ui-button ui-button-primary" disabled={busy || !name.trim()}>{busy ? 'Ativando…' : 'Ativar Connect'}</button>
      </form>}
    {problem && <p className="control-feedback" role="alert">{problem}</p>}
  </>;
}

function PairingStep({ onBack }: { onBack: () => void }) {
  const { status, refresh } = useConnect();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState('');
  if (!status?.active) return <>
    <p>O pareamento precisa do Connect ativo.</p>
    <button type="button" className="ui-button" onClick={onBack}>Ativar o Connect</button>
  </>;

  async function pair(fingerprint: string) {
    setBusy(true);
    setProblem('');
    try { await connectApi.pair(fingerprint, null); }
    catch (cause) { setProblem(connectError(cause)); }
    finally { refresh(); setBusy(false); }
  }

  const waiting = busy || status.pairingConnecting || status.pairings.length > 0;
  return <>
    <p>No outro computador, abra o SYNC, ative o Connect e use a mesma rede. Depois confirme o mesmo código nos dois.</p>
    {status.peers.length > 0 && <p role="status"><strong>{status.peers.length === 1 ? '1 computador pareado.' : `${status.peers.length} computadores pareados.`}</strong></p>}
    <ConnectPending />
    {status.nearby.length > 0 ? <ul className="setup-nearby">{status.nearby.map(device => <li key={device.fingerprint}>
      <SensitiveValue kind="name" label="Nome do computador próximo" value={device.name} />
      {device.compatible ? <button type="button" className="ui-button" disabled={waiting} onClick={() => void pair(device.fingerprint)}>Parear</button>
        : <small>Versão incompatível</small>}
    </li>)}</ul> : !waiting && <p className="motion-loading" role="status">{status.discoveryAvailable
      ? 'Procurando computadores na sua rede…' : 'A busca na rede está indisponível. Use "Parear por endereço" em Dispositivos.'}</p>}
    {problem && <p className="control-feedback" role="alert">{problem}</p>}
  </>;
}

function FoldersStep({ onReady }: { onReady: () => void }) {
  const [memory, setMemory] = useState<MemoryStatus>();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState('');
  const enabled = memory?.enabled === true;
  const ready = useRef(onReady);
  ready.current = onReady;

  useEffect(() => { if (enabled) ready.current(); }, [enabled]);
  useEffect(() => {
    let active = true;
    void memoryApi.status().then(result => { if (active) setMemory(result); })
      .catch(cause => { if (active) setProblem(memoryErrorMessage(cause, 'A Memória está indisponível.')); });
    return () => { active = false; };
  }, []);

  async function enable() {
    if (!memory) return;
    setBusy(true);
    setProblem('');
    try {
      const saved = await memoryApi.enable(memory.requiredConsentVersion);
      setMemory({ ...memory, enabled: saved.enabled, paused: saved.paused });
    } catch (cause) { setProblem(memoryErrorMessage(cause, 'Não foi possível ativar a Memória.')); }
    finally { setBusy(false); }
  }

  const available = memory?.database.state === 'available';
  return <>
    {!memory && !problem && <p className="motion-loading" role="status">Consultando a Memória…</p>}
    {memory && !available && <p role="status">A Memória está indisponível agora. Você pode voltar a este passo em Configurações.</p>}
    {available && !enabled && <>
      <p>A Memória organiza sua atividade num banco local, neste computador. Ela só acompanha as pastas e fontes que você autorizar.</p>
      <p>Você pode pausar, desativar, definir por quanto tempo guardar e apagar tudo.</p>
      <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => void enable()}>
        {busy ? 'Ativando…' : 'Aceitar e ativar a Memória'}</button>
    </>}
    {available && enabled && <MemoryFolders enabled paused={memory.paused} />}
    {problem && <p className="control-feedback" role="alert">{problem}</p>}
  </>;
}
