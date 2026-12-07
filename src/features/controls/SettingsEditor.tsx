import { useState } from 'react';
import type { Settings } from '../../core/devices';
import { native } from '../../platform/window';

function initialSettings(settings: Settings) {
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

  return <section className="module-panel glass-surface">
    <h2>Despertar pela rede</h2>
    <form className="device-settings" onSubmit={async e => {
      e.preventDefault();
      const saved = await save({
        ...draft,
        wakeTarget: wakeEnabled ? { mac: mac.trim(), broadcast: broadcast.trim() } : null,
      });
      if (saved) close();
    }}>
      <label className="check-label"><input type="checkbox" checked={wakeEnabled} disabled={busy} onChange={e => setWakeEnabled(e.target.checked)}/>Configurar despertar do PC gamer</label>
      {wakeEnabled && <>
        <label>MAC da placa de rede do PC gamer<input required disabled={busy} value={mac} placeholder="02:11:22:33:44:55" onChange={e => setMac(e.target.value)}/></label>
        <label>Broadcast da rede<input required disabled={busy} value={broadcast} onChange={e => setBroadcast(e.target.value)}/></label>
        <small>Esses dados identificam quem receberá o despertar. Use este controle a partir de outro dispositivo ligado.</small>
      </>}

      {!native && <p className="control-feedback" role="status">Para salvar as configurações, abra o app desktop com <code>npm run desktop</code>.</p>}
      <div className="device-actions"><button className="ui-button ui-button-primary" type="submit" disabled={!native || busy}>Salvar configuração</button>
        <button className="ui-button" type="button" disabled={busy} onClick={close}>Cancelar</button></div>
    </form>
  </section>;
}
