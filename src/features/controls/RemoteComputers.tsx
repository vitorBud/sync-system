import { invoke } from '@tauri-apps/api/core';
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { availability, isDeviceLabel, projectDevices, rustdeskConfigured } from '../../core/connectivity';
import type { Device } from '../../core/devices';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native } from '../../platform/window';
import { useConnect } from '../connect/useConnect';
import { readLocalSetup, saveLocalSetup, setups, SetupIcon, SetupPicker } from '../overview/LocalSetup';
import { ConnectivityDetails } from './ConnectivityDetails';
import { RemoveComputerDialog } from './RemoveComputerDialog';
import { useRemoteComputers } from './useRemoteComputers';
import type { RemoteComputer, RemoteDraft } from './api';

const emptyDraft: RemoteDraft = { deviceId: null, name: '', kind: null, rustdeskId: null, connectFingerprint: null };

export function RemoteComputers({ onOpenGuide, startAdding = false, startEditId, localDetail, localAction,
  systemName, wakeDevice, wakeTargetId }: {
  onOpenGuide?: () => void;
  startAdding?: boolean;
  startEditId?: string;
  localDetail?: string;
  localAction?: ReactNode;
  systemName?: ReactNode;
  wakeDevice?: Device;
  wakeTargetId?: string;
}) {
  const heading = useId();
  const { remote, loading, error, busy, attempts, refresh, save, remove, connect } = useRemoteComputers();
  const { status } = useConnect();
  const [localSetup, setLocalSetup] = useState(readLocalSetup);
  const [identifying, setIdentifying] = useState(false);
  const [activeId, setActiveId] = useState<string>();
  const [draft, setDraft] = useState<RemoteDraft | null>(null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);
  const [removing, setRemoving] = useState<RemoteComputer | null>(null);
  const [utility, setUtility] = useState(false);
  const consumed = useRef('');
  const peerSlots = useRef(new Map<string, string>());
  const computers = remote?.settings.computers ?? [];
  const peers = status?.peers ?? [];
  const options = peers.map(peer => {
    let slot = peerSlots.current.get(peer.deviceId);
    if (!slot) {
      slot = `peer-${peerSlots.current.size + 1}`;
      peerSlots.current.set(peer.deviceId, slot);
    }
    return { peer, slot };
  });
  const devices = projectDevices(computers, peers).filter(device => device.computer);
  const edited = computers.find(item => item.deviceId === draft?.deviceId);

  useEffect(() => {
    const intent = startEditId ?? (startAdding ? 'add' : '');
    if (!intent) { consumed.current = ''; return; }
    if (!remote || intent === consumed.current) return;
    consumed.current = intent;
    const computer = remote.settings.computers.find(item => item.deviceId === startEditId);
    if (startEditId && !computer) {
      setFeedback({ text: 'O computador selecionado não está mais cadastrado.', error: true });
      return;
    }
    setDraft(computer ?? emptyDraft);
    setFeedback(null);
  }, [remote, startAdding, startEditId]);

  async function run(task: () => Promise<void>) {
    setUtility(true);
    setFeedback(null);
    try { await task(); }
    catch (error) {
      setFeedback({ text: typeof error === 'string' ? maskedText(error) : 'Não foi possível concluir essa ação.', error: true });
    } finally { setUtility(false); }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || busy || utility || !isDeviceLabel(draft.name)) return;
    void run(async () => {
      await save({
        deviceId: draft.deviceId, name: draft.name.trim(), kind: draft.kind,
        rustdeskId: draft.rustdeskId?.replace(/\s/g, '').replace(/^0+/, '') ?? null,
        connectFingerprint: draft.connectFingerprint,
      });
      setDraft(null);
      setFeedback({ text: 'Computador salvo.' });
    });
  }

  const pending = busy || utility;
  const chosenPeer = options.find(({ peer }) => peer.fingerprint === draft?.connectFingerprint);

  return <>
    <section className="module-panel glass-surface device-local-panel" aria-label="Este computador">
      <div className="device-local-identity">
        <div className="device-emblem"><SetupIcon setup={localSetup} /></div>
        <div className="device-local-title">
          {localSetup && <span>Este computador</span>}
          <h2>{localSetup?.label ?? 'Este computador'}</h2>
          {native && localDetail && <p>{localDetail}{systemName && <> · {systemName}</>}</p>}
          <div className="device-actions">
            <button className="ui-button" type="button" onClick={() => setIdentifying(true)}>
              {localSetup ? 'Alterar identificação' : 'Identificar dispositivo'}
            </button>
            {localAction}
          </div>
        </div>
      </div>
      <div className="device-rustdesk">
        <h2>RustDesk</h2>
        {!native && <p>Abra o Sync System para desktop para configurar uma conexão.</p>}
        {remote?.localId && <p>Seu ID <SensitiveValue kind="rustdesk" label="Seu ID RustDesk" value={remote.localId} /></p>}
        {remote?.clientInstalled && !remote.localId && <p>Veja seu ID na tela inicial do RustDesk.</p>}
        {remote && !remote.clientInstalled && <p>Instale o RustDesk em cada computador que você quer conectar.</p>}
        {loading && !remote && <p role="status">Verificando RustDesk…</p>}
        <div className="device-actions">
          {remote?.localId && <button className="ui-button" type="button" disabled={pending}
            onClick={() => void run(async () => {
              if (!remote.localId) return;
              await navigator.clipboard.writeText(remote.localId);
              setFeedback({ text: 'ID copiado. Cole no Sync do outro computador.' });
            })}>Copiar meu ID</button>}
          {remote?.clientInstalled && <button className="ui-button" type="button" disabled={pending}
            onClick={() => void run(() => invoke('open_remote_client'))}>Abrir RustDesk</button>}
          {native && remote && !remote.clientInstalled && <button className="ui-button" type="button" disabled={pending}
            onClick={() => void run(() => invoke('open_rustdesk_guide'))}>Instalar RustDesk</button>}
          {native && (!remote?.localId || error) && <button className="ui-button" type="button" disabled={pending || loading}
            onClick={() => void refresh(true)}>Verificar RustDesk</button>}
        </div>
      </div>
    </section>
    <section className="remote-computers" aria-labelledby={heading}>
      <header className="device-list-header">
        <h2 id={heading}>Computadores cadastrados</h2>
        <div className="module-tools">
          {onOpenGuide && <button type="button" className="ui-button" onClick={onOpenGuide}>Como conectar</button>}
          {native && <button type="button" className="ui-button ui-button-primary" disabled={!!(pending || !remote || draft)}
            onClick={() => { setFeedback(null); setDraft(emptyDraft); }}>Adicionar computador</button>}
        </div>
      </header>
      {error && <p className="control-feedback" role="alert">{error}</p>}
      {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
      {draft && remote && <form className="module-panel glass-surface device-settings remote-computer-settings" onSubmit={submit}>
        <h2>{draft.deviceId ? 'Editar computador' : 'Novo computador'}</h2>
        <div className="remote-computer-inputs">
          <SensitiveInput kind="name" label="Nome de exibição" required maxLength={60}
            disabled={pending} value={draft.name}
            onChange={name => setDraft({ ...draft, name })} />
          <SensitiveInput kind="rustdesk" label="ID RustDesk do outro computador" inputMode="numeric"
            maxLength={24} disabled={pending} value={draft.rustdeskId ?? ''}
            onChange={rustdeskId => setDraft({ ...draft, rustdeskId: rustdeskId.trim() ? rustdeskId : null })} />
          <label>Tipo do computador
            <select value={draft.kind ?? ''} disabled={pending}
              onChange={event => setDraft({ ...draft, kind: setups.find(setup => setup.id === event.target.value)?.id ?? null })}>
              <option value="">Não informado</option>
              {setups.map(setup => <option key={setup.id} value={setup.id}>{setup.label}</option>)}
            </select>
          </label>
          <label>Vincular ao SYNC Connect
            <select value={chosenPeer?.slot ?? (draft.connectFingerprint ? 'saved' : '')} disabled={pending}
              onChange={event => setDraft({ ...draft, connectFingerprint: event.target.value === '' ? null
                : options.find(option => option.slot === event.target.value)?.peer.fingerprint ?? draft.connectFingerprint })}>
              <option value="">Sem vínculo</option>
              {!chosenPeer && draft.connectFingerprint && <option value="saved">Pareamento anterior</option>}
              {options.map(({ peer, slot }) => <option key={peer.deviceId} value={slot}>Connect {slot.slice(5)}</option>)}
            </select>
          </label>
        </div>
        {chosenPeer && <p>Nome anunciado pelo Connect <SensitiveValue kind="name" label="Nome anunciado" value={chosenPeer.peer.name} /></p>}
        <small>O nome de exibição aparece na Visão Geral. Escolha um nome como “PC Gamer”, sem incluir dados de conexão.</small>
        {draft.name && !isDeviceLabel(draft.name) && <small>Escolha um nome próprio para o cartão.</small>}
        <div className="device-actions">
          <button type="submit" className="ui-button ui-button-primary"
            disabled={pending || !isDeviceLabel(draft.name) || !(draft.rustdeskId || draft.connectFingerprint)}>Salvar computador</button>
          <button className="ui-button" type="button" disabled={pending} onClick={() => { setDraft(null); setFeedback(null); }}>Cancelar</button>
          {edited && <button type="button" className="ui-button ui-button-danger" disabled={pending}
            onClick={() => { setFeedback(null); setRemoving(edited); }}>Remover da lista</button>}
        </div>
      </form>}
      {devices.length > 0 && <ul className="remote-computer-list">
        {devices.map(device => {
          const computer = device.computer!;
          const active = activeId === device.id;
          const attempt = attempts[device.id];
          return <li key={device.id} className="remote-device-card glass-surface">
            <button type="button" className="remote-device-toggle" aria-expanded={active}
              onClick={() => setActiveId(active ? undefined : device.id)}>
              <span className="device-emblem"><SetupIcon setup={setups.find(setup => setup.id === computer.kind)} /></span>
              <span><strong>{device.label}</strong><small>{availability(device.peer, attempt).label}</small></span>
              <Icon name="chevron" />
            </button>
            {active && <div className="remote-device-actions">
              <p className="sensitive-device-details">
                {computer.rustdeskId && <span>ID RustDesk <SensitiveValue kind="rustdesk" label="ID RustDesk cadastrado" value={computer.rustdeskId} /></span>}
                {computer.systemName && <span>Sistema <SensitiveValue kind="name" label="Nome do sistema" value={computer.systemName} /></span>}
              </p>
              <div className="device-actions">
                <button type="button" className="ui-button ui-button-primary" aria-label={'Conectar a ' + device.label}
                  disabled={!!(pending || draft || !remote?.clientInstalled || !rustdeskConfigured(computer, remote?.localId))}
                  onClick={() => void connect(device.id)}>{attempt?.state === 'starting' ? 'Abrindo…' : 'Conectar'}</button>
                <button className="ui-button" type="button" aria-label={'Editar ' + device.label}
                  disabled={!!(pending || draft)} onClick={() => { setFeedback(null); setDraft(computer); }}>Editar</button>
              </div>
              {attempt && <p role={attempt.state === 'failed' ? 'alert' : 'status'} className={'control-feedback' + (attempt.state === 'starting' ? ' motion-loading' : '')}>{attempt.message}</p>}
              <ConnectivityDetails device={device} remote={remote} attempt={attempt} wake={wakeTargetId === device.id ? wakeDevice : undefined} />
            </div>}
          </li>;
        })}
      </ul>}
      {remote && computers.length === 0 && !draft && <div className="module-empty">
        <h3>Nenhum computador cadastrado</h3>
        <p>Cadastre o ID exibido no RustDesk ou vincule um dispositivo já pareado no Connect.</p>
      </div>}
    </section>
    {identifying && <Dialog title="Identificar este computador" onCancel={() => setIdentifying(false)}>
      {close => <><SetupPicker current={localSetup} onSelect={setup => {
        saveLocalSetup(setup);
        setLocalSetup(setup);
        close();
      }} />
      <div className="sync-dialog-actions"><DialogDismiss className="ui-button">Cancelar</DialogDismiss></div></>}
    </Dialog>}
    {removing && <RemoveComputerDialog computer={removing} busy={pending}
      error={feedback?.error ? feedback.text : undefined} onCancel={() => { setRemoving(null); setFeedback(null); }}
      onConfirm={close => void run(async () => {
        await remove(removing.deviceId);
        close(() => setRemoving(null));
        setDraft(null);
        setFeedback({ text: 'Computador removido.' });
      })} />}
  </>;
}
