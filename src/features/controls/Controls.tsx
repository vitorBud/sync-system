import { useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { deviceAvailability, projectDevices, relinkCandidates } from '../../core/connectivity';
import type { Device, Settings } from '../../core/devices';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { connectApi, connectError } from '../connect/api';
import { ConnectPending } from '../connect/ConnectPending';
import { useConnect } from '../connect/useConnect';
import type { GuideTopic } from '../guides/Guides';
import { computerSetup, readLocalSetup, saveLocalSetup, setups, SetupIcon, SetupPicker } from '../overview/LocalSetup';
import { native } from '../../platform/window';
import { StorageRecovery } from '../recovery/StorageRecovery';
import type { RemoteComputer, RemoteDraft } from './api';
import { ComputerDialog, emptyDraft } from './ComputerDialog';
import { LocalDetail, RemoteDetail } from './DeviceDetail';
import { RemoveComputerDialog } from './RemoveComputerDialog';
import { ShutdownDialog } from './ShutdownDialog';
import { useControlCenter } from './useControlCenter';
import { useRemoteComputers } from './useRemoteComputers';
import './devices.css';

const fallbackSettings: Settings = { version: 1, wakeTarget: null };

export type DeviceEntry = { type: 'add' } | { type: 'edit'; id: string } | { type: 'connect' } | { type: 'select'; id: string };

export function Controls({ onOpenGuide, entry }: {
  onOpenGuide?: (topic: GuideTopic) => void;
  entry?: DeviceEntry;
}) {
  const { catalog, settings, busy, error, feedback, controlCenter } = useControlCenter();
  const { remote, error: remoteError, remove, busy: remoteBusy } = useRemoteComputers();
  const { status, error: connectFailure, storageFailed, refresh } = useConnect();
  const [selected, setSelected] = useState<string>();
  const [draft, setDraft] = useState<RemoteDraft | null>(null);
  const [removing, setRemoving] = useState<RemoteComputer | null>(null);
  const [removeError, setRemoveError] = useState('');
  const [shutdown, setShutdown] = useState<Device | null>(null);
  const [identifying, setIdentifying] = useState(false);
  const [localSetup, setLocalSetup] = useState(readLocalSetup);
  const [pairing, setPairing] = useState('');
  const [pairError, setPairError] = useState('');
  const consumed = useRef<DeviceEntry>(undefined);

  const computers = remote?.settings.computers ?? [];
  const devices = projectDevices(computers, status?.peers ?? []);
  const current = selected === 'local' ? undefined : devices.find(device => device.id === selected) ?? (selected ? undefined : devices[0]);
  const showLocal = !current;
  const localDevice = catalog?.devices.find(device => device.id === 'local_pc');
  const wakeDevice = catalog?.devices.find(device => device.id === 'gamer_wake');
  const shutdownAction = localDevice?.capabilities.find(capability => capability.actionId === 'shutdown');
  const wakeAction = wakeDevice?.capabilities.find(capability => capability.actionId === 'wake');
  const wake = wakeDevice && wakeAction ? { device: wakeDevice, action: wakeAction } : undefined;
  const wakeTargetId = settings?.wakeTarget?.deviceId;

  useEffect(() => {
    if (!entry || entry === consumed.current) return;
    if (entry.type === 'edit' && !remote) return;
    consumed.current = entry;
    if (entry.type === 'add') setDraft(emptyDraft);
    if (entry.type === 'select') setSelected(entry.id);
    if (entry.type === 'edit') {
      const computer = remote?.settings.computers.find(item => item.deviceId === entry.id);
      if (computer) { setSelected(computer.deviceId); setDraft(computer); }
    }
    if (entry.type === 'connect') {
      const pending = document.getElementById('connect-pending-title');
      if (pending) { pending.focus({ preventScroll: true }); pending.scrollIntoView({ block: 'start' }); return; }
      setSelected('local');
      requestAnimationFrame(() => document.getElementById('hub-connect-title')?.focus());
    }
  }, [entry, remote]);

  function wakeNow() {
    controlCenter.clearMessages();
    if (wakeDevice && wakeAction) void controlCenter.execute({ deviceId: wakeDevice.id, actionId: 'wake' });
  }

  async function pair(fingerprint: string) {
    setPairing(fingerprint);
    setPairError('');
    try { await connectApi.pair(fingerprint, null); }
    catch (cause) { setPairError(connectError(cause)); }
    finally { refresh(); setPairing(''); }
  }

  const online = devices.filter(device => device.peer?.state === 'online').length;
  const pairingBusy = !!pairing || !!status?.pairingConnecting || !!status?.pairings.length;

  return <div className="module devices-view">
    <header className="module-header">
      <div>
        <h1>Dispositivos</h1>
        <p className="hub-subtitle">{devices.length === 1 ? '1 computador' : `${devices.length} computadores`}
          {!!status?.peers.length && ` · ${online} online`}</p>
      </div>
      <div className="module-tools">
        {onOpenGuide && <button type="button" className="ui-button hub-quiet" onClick={() => onOpenGuide('remote')}>
          <Icon name="guides" />Como conectar</button>}
        {native && <button type="button" className="ui-button ui-button-primary" disabled={!remote || !!draft}
          onClick={() => setDraft(emptyDraft)}><Icon name="add" />Adicionar</button>}
      </div>
    </header>

    {[error, remoteError, connectFailure, pairError].filter(Boolean).map(message =>
      <p key={message} className="control-feedback" role="alert">{message}</p>)}
    {storageFailed && <div className="device-actions"><StorageRecovery store="connect" onRestored={refresh} /></div>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    <ConnectPending />

    <div className="hub">
      <nav className="hub-list glass-surface" aria-label="Computadores">
        <button type="button" className="hub-row" aria-current={showLocal || undefined} onClick={() => setSelected('local')}>
          <span className="hub-row-emblem" data-state="available"><SetupIcon setup={localSetup} /></span>
          <span className="hub-row-copy"><strong>{localSetup?.label ?? 'Este computador'}</strong><small>{localSetup ? 'Este computador' : 'Você está aqui'}</small></span>
        </button>
        {devices.length > 0 && <p className="hub-group">Seus computadores</p>}
        {devices.map(device => {
          const present = deviceAvailability(device);
          const setup = setups.find(item => item.id === device.computer?.kind) ?? computerSetup(device.label);
          return <button key={device.id} type="button" className="hub-row" aria-current={current?.id === device.id || undefined}
            onClick={() => setSelected(device.id)}>
            <span className="hub-row-emblem" data-state={present.state}><SetupIcon setup={setup} /></span>
            <span className="hub-row-copy"><strong>{device.label}</strong><small>{present.label}</small></span>
            {device.computer && device.computer.deviceId === wakeTargetId && <Icon name="power" />}
          </button>;
        })}
        {!!status?.active && status.nearby.length > 0 && <>
          <p className="hub-group">Encontrados na rede</p>
          {status.nearby.map(device => <div key={device.fingerprint} className="hub-row hub-row-nearby">
            <span className="hub-row-emblem"><SetupIcon /></span>
            <span className="hub-row-copy"><SensitiveValue kind="name" label="Nome do dispositivo próximo" value={device.name} />
              <small>{device.compatible ? 'Pronto para parear' : 'Versão incompatível'}</small></span>
            {device.compatible && <button type="button" className="ui-button" disabled={pairingBusy}
              onClick={() => void pair(device.fingerprint)}>{pairing === device.fingerprint ? '…' : 'Parear'}</button>}
          </div>)}
        </>}
        {native && <button type="button" className="hub-row hub-row-add" disabled={!remote || !!draft} onClick={() => setDraft(emptyDraft)}>
          <span className="hub-row-emblem"><Icon name="add" /></span>
          <span className="hub-row-copy"><strong>Adicionar computador</strong><small>Pelo ID RustDesk ou Connect</small></span>
        </button>}
      </nav>

      <div className="hub-detail" aria-live="polite">
        {showLocal ? <LocalDetail setup={localSetup} localDevice={localDevice} shutdown={shutdownAction}
          wake={wakeTargetId ? undefined : wake} settings={settings ?? fallbackSettings}
          controlBusy={busy !== null} controlRefreshing={busy === 'refresh'}
          onIdentify={() => setIdentifying(true)} onShutdown={() => { controlCenter.clearMessages(); if (localDevice) setShutdown(localDevice); }}
          onWake={wakeNow} onSaveSettings={value => controlCenter.saveSettings(value)}
          onRefresh={() => void controlCenter.refresh()} onGuide={onOpenGuide} />
          : current && <RemoteDetail key={current.id} device={current} localSetup={localSetup} candidates={relinkCandidates(devices)}
            wake={current.computer && current.computer.deviceId === wakeTargetId ? wake : undefined}
            controlBusy={busy !== null} onWake={wakeNow}
            onEdit={() => setDraft(current.computer ?? { ...emptyDraft, connectFingerprint: current.peer?.fingerprint ?? null })} />}
      </div>
    </div>

    {draft && <ComputerDialog initial={draft} onClose={() => setDraft(null)}
      onSaved={() => setDraft(null)}
      onRemove={computer => { setDraft(null); setRemoveError(''); setRemoving(computer); }} />}
    {removing && <RemoveComputerDialog computer={removing} busy={remoteBusy} error={removeError || undefined}
      onCancel={() => setRemoving(null)}
      onConfirm={close => void remove(removing.deviceId)
        .then(() => close(() => { setRemoving(null); setSelected('local'); }))
        .catch(() => setRemoveError('Não foi possível remover o computador.'))} />}
    {identifying && <Dialog title="Identificar este computador" onCancel={() => setIdentifying(false)}>
      {close => <><SetupPicker current={localSetup} onSelect={setup => {
        saveLocalSetup(setup);
        setLocalSetup(setup);
        close();
      }} />
      <div className="sync-dialog-actions"><DialogDismiss className="ui-button">Cancelar</DialogDismiss></div></>}
    </Dialog>}
    {shutdown && <ShutdownDialog machine={shutdown.detail} busy={busy !== null} error={error} cancel={() => setShutdown(null)}
      confirm={close => { void controlCenter.execute({ deviceId: shutdown.id, actionId: 'shutdown', confirmed: true })
        .then(success => { if (success) close(() => setShutdown(null)); }); }} />}
  </div>;
}
