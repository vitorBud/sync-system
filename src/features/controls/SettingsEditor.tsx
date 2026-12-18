import { useState } from 'react';
import { SensitiveInput } from '../../design-system/privacy/SensitiveValue';
import type { Settings } from '../../core/devices';
import { native } from '../../platform/window';
import { deviceLabel } from '../../core/connectivity';
import { useRemoteComputers } from './useRemoteComputers';

function initialSettings(settings: Settings): Settings {
  if (settings.wakeTarget) return settings;
  try {
    const legacy = JSON.parse(localStorage.getItem('sync.wake') ?? 'null');
    if (typeof legacy?.mac === 'string' && typeof legacy?.broadcast === 'string') {
      return { ...settings, wakeTarget: { mac: legacy.mac, broadcast: legacy.broadcast } };
    }
  } catch { /* Keep an unconfigured target. */ }
  return settings;
}
export function SettingsEditor({ settings, busy, save, close }: {
  settings: Settings; busy: boolean; save: (settings: Settings) => Promise<boolean>; close: () => void;
}) {
  const [draft] = useState(() => initialSettings(settings));
  const [wakeEnabled, setWakeEnabled] = useState(draft.wakeTarget !== null);
  const [mac, setMac] = useState(draft.wakeTarget?.mac ?? '');
  const [broadcast, setBroadcast] = useState(draft.wakeTarget?.broadcast ?? '255.255.255.255');
  const [deviceId, setDeviceId] = useState(draft.wakeTarget?.deviceId);
  const computers = useRemoteComputers().remote?.settings.computers ?? [];
  const bound = computers.findIndex(computer => computer.deviceId === deviceId);

  return <section className="module-panel glass-surface">
    <h2>Despertar pela rede</h2>
    <form className="device-settings" onSubmit={async e => {
      e.preventDefault();
      const saved = await save({
        ...draft,
        wakeTarget: wakeEnabled ? { mac: mac.trim(), broadcast: broadcast.trim(), deviceId } : null,
      });
      if (saved) close();
    }}>
      <label className="check-label"><input type="checkbox" checked={wakeEnabled} disabled={busy} onChange={e => setWakeEnabled(e.target.checked)}/>Configurar despertar do PC gamer</label>
      {wakeEnabled && <>
        <label>Vincular a um computador cadastrado
          <select value={bound < 0 ? '' : String(bound)} disabled={busy}
            onChange={event => setDeviceId(event.target.value === '' ? undefined : computers[Number(event.target.value)]?.deviceId)}>
            <option value="">Sem vínculo</option>
            {computers.map((computer, index) => <option key={computer.deviceId} value={index}>{deviceLabel(computer.name)}</option>)}
          </select>
        </label>
        <SensitiveInput kind="mac" label="MAC da placa de rede do PC gamer" required disabled={busy} value={mac} onChange={setMac} />
        <SensitiveInput kind="ipv4" label="Broadcast da rede" required disabled={busy} value={broadcast} onChange={setBroadcast} />
        <small>Use o broadcast da rede onde o destino está ligado por cabo. Fora dessa rede, o despertar precisa de um equipamento autorizado em casa.</small>
      </>}

      {!native && <p className="control-feedback" role="status">Para salvar as configurações, abra o app desktop com <code>npm run desktop</code>.</p>}
      <div className="device-actions"><button className="ui-button ui-button-primary" type="submit"
        disabled={!native || busy || wakeEnabled && (!mac.trim() || !broadcast.trim())}>Salvar configuração</button>
        <button className="ui-button" type="button" disabled={busy} onClick={close}>Cancelar</button></div>
    </form>
  </section>;
}
