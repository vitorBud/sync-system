import { useEffect, useState } from 'react';
import type { Settings } from '../../core/devices';
import { native } from '../../platform/window';
import {
  clearPs5Credential, discoverPs5, hasPs5Credential, savePs5Credential,
} from '../../platform/controlTransport';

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
  const [draft, setDraft] = useState(() => initialSettings(settings));
  const [wakeEnabled, setWakeEnabled] = useState(draft.wakeTarget !== null);
  const [mac, setMac] = useState(draft.wakeTarget?.mac ?? '');
  const [broadcast, setBroadcast] = useState(draft.wakeTarget?.broadcast ?? '255.255.255.255');

  const [ps5Enabled, setPs5Enabled] = useState(Boolean(draft.ps5Target));
  const [ps5Ip, setPs5Ip] = useState(draft.ps5Target?.ip ?? '');
  const [ps5Name, setPs5Name] = useState(draft.ps5Target?.name ?? '');
  const [ps5Credential, setPs5Credential] = useState('');
  const [hasCred, setHasCred] = useState(false);
  const [ps5Note, setPs5Note] = useState('');
  const [discovering, setDiscovering] = useState(false);

  useEffect(() => {
    void hasPs5Credential().then(setHasCred).catch(() => {});
  }, []);

  async function findPs5() {
    setDiscovering(true);
    setPs5Note('');
    try {
      const found = await discoverPs5();
      if (found.length === 0) {
        setPs5Note('Nenhum PS5 respondeu na rede local. Verifique se está ligado ou em Repouso com rede ativa.');
      } else {
        const first = found[0];
        setPs5Enabled(true);
        setPs5Ip(first.ip);
        if (first.hostName) setPs5Name(first.hostName);
        setPs5Note(`Encontrado: ${first.hostName ?? 'PS5'} em ${first.ip} (${first.state === 'awake' ? 'Ligado' : 'Em repouso'}).`);
      }
    } catch (error) {
      setPs5Note(String(error instanceof Error ? error.message : error));
    } finally {
      setDiscovering(false);
    }
  }

  return <section className="card device-card">
    <h2>Rede e dispositivos</h2>
    <form className="device-settings" onSubmit={async e => {
      e.preventDefault();
      setPs5Note('');
      if (ps5Enabled && ps5Credential.trim()) {
        try {
          await savePs5Credential(ps5Credential.trim());
          setHasCred(true);
          setPs5Credential('');
        } catch (error) {
          setPs5Note(String(error instanceof Error ? error.message : error));
          return;
        }
      }
      const saved = await save({
        ...draft,
        wakeTarget: wakeEnabled ? { mac: mac.trim(), broadcast: broadcast.trim() } : null,
        ps5Target: ps5Enabled ? { ip: ps5Ip.trim(), name: ps5Name.trim() || null } : null,
      });
      if (saved) close();
    }}>
      <label className="check-label"><input type="checkbox" checked={wakeEnabled} disabled={busy} onChange={e => setWakeEnabled(e.target.checked)}/>Configurar despertar do PC gamer</label>
      {wakeEnabled && <>
        <label>MAC da placa de rede do PC gamer<input required disabled={busy} value={mac} placeholder="02:11:22:33:44:55" onChange={e => setMac(e.target.value)}/></label>
        <label>Broadcast da rede<input required disabled={busy} value={broadcast} onChange={e => setBroadcast(e.target.value)}/></label>
        <small>Esses dados identificam quem receberá o despertar. Use este controle a partir de outro dispositivo ligado.</small>
      </>}

      <label className="check-label"><input type="checkbox" checked={ps5Enabled} disabled={busy} onChange={e => setPs5Enabled(e.target.checked)}/>Configurar despertar do PlayStation 5</label>
      {ps5Enabled && <>
        <div className="device-actions">
          <button type="button" disabled={busy || discovering} onClick={() => void findPs5()}>
            {discovering ? 'Buscando PS5…' : 'Buscar PS5 na rede'}
          </button>
        </div>
        <label>IP local do PS5<input required disabled={busy} value={ps5Ip} placeholder="192.168.1.50" onChange={e => setPs5Ip(e.target.value)}/></label>
        <label>Nome do console (opcional)<input disabled={busy} value={ps5Name} placeholder="PS5 da Sala" onChange={e => setPs5Name(e.target.value)}/></label>
        <label>Credencial PS5 (user-credential / regist-key)
          <input type="password" autoComplete="new-password" disabled={busy} value={ps5Credential}
            placeholder={hasCred ? 'Salva no cofre (preencha só para trocar)' : 'Cole a credencial de wake-up do PS5'}
            onChange={e => setPs5Credential(e.target.value)}/>
        </label>
        {hasCred && <button type="button" className="text-button" disabled={busy} onClick={() => void clearPs5Credential().then(() => {
          setHasCred(false);
          setPs5Note('Credencial do PS5 removida do cofre.');
        })}>Remover credencial do PS5</button>}
        <small>No PS5, ative Modo de Repouso com rede ativa e &quot;Habilitar acionamento do PS5 pela rede&quot;. A credencial fica salva no cofre do Windows.</small>
      </>}
      {ps5Note && <p className="control-feedback" role="status">{ps5Note}</p>}

      <label>Porta do Sunshine neste PC<input type="number" required min={1024} max={65534} disabled={busy}
        value={draft.sunshinePort} onChange={e => setDraft({ ...draft, sunshinePort: Number(e.target.value) })}/></label>
      <small>Use 47989 se você não alterou a porta nas configurações do Sunshine. Os dados são salvos somente neste computador.</small>
      {!native && <p className="control-feedback" role="status">Para salvar as configurações, abra o app desktop com <code>npm run desktop</code>.</p>}
      <div className="device-actions"><button disabled={!native || busy} type="submit">Salvar configuração</button>
        <button disabled={busy} type="button" onClick={close}>Cancelar</button></div>
    </form>
  </section>;
}