import { useState } from 'react';
import type { Capability, Device, Settings } from '../../core/devices';
import type { GuideTopic } from '../guides/Guides';
import { RemoteComputers } from './RemoteComputers';
import { SettingsEditor } from './SettingsEditor';
import { ShutdownDialog } from './ShutdownDialog';
import { useControlCenter } from './useControlCenter';
import { ConnectPanel } from '../connect/ConnectPanel';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';

const fallbackSettings: Settings = {
  version: 1,
  wakeTarget: null,
};

export type DeviceEntry = { type: 'add' } | { type: 'edit'; id: string } | { type: 'connect' };

export function Controls({ onOpenGuide, entry }: {
  onOpenGuide?: (topic: GuideTopic) => void;
  entry?: DeviceEntry;
}) {
  const { catalog, settings, busy, error, feedback, controlCenter } = useControlCenter();
  const [editing, setEditing] = useState(false);
  const [shutdown, setShutdown] = useState<Device | null>(null);
  const activeSettings = settings ?? fallbackSettings;
  const localDevice = catalog?.devices.find(device => device.id === 'local_pc');
  const wakeDevice = catalog?.devices.find(device => device.id === 'gamer_wake');
  const shutdownAction = localDevice?.capabilities.find(capability => capability.actionId === 'shutdown');
  const wakeAction = wakeDevice?.capabilities.find(capability => capability.actionId === 'wake');

  function execute(device: Device, capability: Capability) {
    controlCenter.clearMessages();
    if (capability.confirmationRequired) { setShutdown(device); return; }
    void controlCenter.execute({ deviceId: device.id, actionId: capability.actionId });
  }
  return <div className="module devices-view">
    <header className="module-header"><h1>Dispositivos</h1></header>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    <ConnectPanel focus={entry?.type === 'connect'} />
    <RemoteComputers
      startAdding={entry?.type === 'add'}
      startEditId={entry?.type === 'edit' ? entry.id : undefined}
      onOpenGuide={onOpenGuide ? () => onOpenGuide('remote') : undefined}
      localDetail={localDevice?.detail}
      wakeDevice={wakeDevice} wakeTargetId={settings?.wakeTarget?.deviceId}
      systemName={localDevice?.systemName && <SensitiveValue kind="name" label="Nome do sistema" value={localDevice.systemName} />}
      localAction={localDevice && shutdownAction && <button type="button" className="ui-button ui-button-danger"
        disabled={busy !== null || !shutdownAction.enabled} title={shutdownAction.reason ?? undefined}
        onClick={() => execute(localDevice, shutdownAction)}>
        {busy === 'shutdown' ? 'Executando…' : 'Desligar este PC'}
      </button>}
    />
    <section className="module-panel glass-surface" aria-labelledby="wake-panel-title">
      <div className="device-heading">
        <h2 id="wake-panel-title">Gerenciamento de energia</h2>
        {wakeDevice && <span className="device-badge">{wakeDevice.status}</span>}
      </div>
      <p>{wakeDevice?.detail ?? (busy ? 'Verificando os controles de energia…' : 'Atualize para verificar os controles de energia.')}</p>
      <div className="device-actions">
        {wakeDevice && wakeAction && <button type="button" className="ui-button ui-button-primary"
          disabled={busy !== null || !wakeAction.enabled} title={wakeAction.reason ?? undefined}
          onClick={() => execute(wakeDevice, wakeAction)}>
          {busy === 'wake' ? 'Executando…' : 'Enviar despertar'}
        </button>}
        <button className="ui-button" type="button" disabled={busy === 'settings'} aria-expanded={editing}
          onClick={() => setEditing(!editing)}>{editing ? 'Fechar configuração' : 'Configurar despertar'}</button>
        <button className="ui-button" type="button" disabled={busy !== null} onClick={() => void controlCenter.refresh()}>
          {busy === 'refresh' ? 'Verificando…' : 'Atualizar'}
        </button>
        {onOpenGuide && <button type="button" className="ui-button" onClick={() => onOpenGuide('wol')}>Tutorial</button>}
      </div>
    </section>
    {editing && <SettingsEditor settings={activeSettings} busy={busy !== null}
      save={value => controlCenter.saveSettings(value)} close={() => setEditing(false)}/>}
    {catalog && catalog.checkedAt > 0 && <small className="checked-at">Verificado às {new Date(catalog.checkedAt).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })}</small>}
    {shutdown && <ShutdownDialog machine={shutdown.detail} busy={busy !== null} error={error} cancel={() => setShutdown(null)}
      confirm={close => { void controlCenter.execute({ deviceId: shutdown.id, actionId: 'shutdown', confirmed: true })
        .then(success => { if (success) close(() => setShutdown(null)); }); }}/>}
  </div>;
}
