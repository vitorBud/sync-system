import { useState } from 'react';
import { native } from '../../platform/window';
import type { ActionId, Capability, Device, Settings } from '../../core/devices';
import type { GuideTopic } from '../guides/Guides';
import { RemoteComputers } from './RemoteComputers';
import { SettingsEditor } from './SettingsEditor';
import { ShutdownDialog } from './ShutdownDialog';
import { useControlCenter } from './useControlCenter';

const fallbackSettings: Settings = {
  version: 1,
  wakeTarget: null,
};

const labels: Record<ActionId, string> = {
  wake: 'Enviar despertar', shutdown: 'Desligar este PC',
};

export function Controls({ onOpenGuide, addingComputer = false }: {
  onOpenGuide?: (topic: GuideTopic) => void;
  addingComputer?: boolean;
}) {
  const { catalog, settings, busy, error, feedback, controlCenter } = useControlCenter();
  const [editing, setEditing] = useState(false);
  const [shutdown, setShutdown] = useState<Device | null>(null);
  const activeSettings = settings ?? fallbackSettings;

  function execute(device: Device, capability: Capability) {
    controlCenter.clearMessages();
    if (capability.confirmationRequired) { setShutdown(device); return; }
    void controlCenter.execute({ deviceId: device.id, actionId: capability.actionId });
  }
  return <div className="controls">
    <div className="section-heading"><span>DISPOSITIVOS &amp; REDE</span>
      <div className="section-tools">
        <button disabled={busy !== null} onClick={() => void controlCenter.refresh()}>{busy === 'refresh' ? 'Verificando…' : 'Atualizar'}</button>
        <button className="accent-btn" disabled={busy === 'settings'} onClick={() => setEditing(!editing)}>Configurar despertar</button>
      </div>
    </div>
    {!native && <p className="control-feedback" role="status">Modo prévia no navegador. Execute <code>npm run desktop</code> para aplicar ações e salvar no Windows.</p>}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    <RemoteComputers startAdding={addingComputer} onOpenGuide={onOpenGuide ? () => onOpenGuide('remote') : undefined} />
    {editing && <SettingsEditor settings={activeSettings} busy={busy !== null}
      save={value => controlCenter.saveSettings(value)} close={() => setEditing(false)}/>}
    {!catalog && <p className="control-feedback" role="status">{busy ? 'Verificando este computador…' : 'Sem verificação atual. Tente Atualizar.'}</p>}
    <div className="devices-grid">
      {catalog?.devices.map(device => {
        return <section key={device.id} className="card device-card">
          <div className="device-heading"><h2>{device.name}</h2>
            <span className={'device-badge' + (device.status === 'Online' ? ' available' : '')}>{device.status}</span></div>
          <p>{device.detail}</p>
          <div className="device-actions">{device.capabilities.map(capability =>
            <button key={capability.actionId}
              className={capability.actionId === 'wake' ? 'primary-action' : 'danger-btn'}
              disabled={busy !== null || !capability.enabled} title={capability.reason ?? undefined}
              onClick={() => execute(device, capability)}>{busy === capability.actionId ? 'Executando…' : labels[capability.actionId]}</button>)}
            {device.id === 'gamer_wake' && <button disabled={busy === 'settings'} onClick={() => setEditing(true)}>Configurar destino</button>}
            {device.id === 'gamer_wake' && onOpenGuide && <button type="button" className="guide-link-btn" onClick={() => onOpenGuide('wol')}>Tutorial</button>}
          </div>
        </section>;
      })}
    </div>
    {catalog && catalog.checkedAt > 0 && <small className="checked-at">Verificado às {new Date(catalog.checkedAt).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })}</small>}
    {shutdown && <ShutdownDialog machine={shutdown.detail} busy={busy !== null} error={error} cancel={() => setShutdown(null)}
      confirm={() => { void controlCenter.execute({ deviceId: shutdown.id, actionId: 'shutdown', confirmed: true })
        .then(success => { if (success) setShutdown(null); }); }}/>}
  </div>;
}
