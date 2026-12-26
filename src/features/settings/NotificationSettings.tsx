import { useEffect, useState } from 'react';
import { invoke } from '../../platform/invoke.ts';

type Preferences = { requests: boolean; transfers: boolean; automations: boolean; devices: boolean; clipboard: boolean };

const categories: { key: keyof Preferences; label: string; help: string }[] = [
  { key: 'requests', label: 'Pedidos', help: 'Pareamentos e arquivos que esperam uma decisão sua.' },
  { key: 'transfers', label: 'Transferências', help: 'Arquivos entregues, recebidos ou interrompidos.' },
  { key: 'clipboard', label: 'Área de transferência', help: 'Itens que outro computador enviou à mão e o resultado do atalho.' },
  { key: 'automations', label: 'Automações', help: 'Automações executadas ou com falha.' },
  { key: 'devices', label: 'Computadores', help: 'Computadores que ficam disponíveis ou param de responder.' },
];

export function NotificationSettings() {
  const [saved, setSaved] = useState<Preferences>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');

  useEffect(() => {
    let alive = true;
    invoke<Preferences>('notification_preferences')
      .then(found => { if (alive) setSaved(found); })
      .catch(cause => { if (alive) setMessage(String(cause)); });
    return () => { alive = false; };
  }, []);

  async function toggle(key: keyof Preferences) {
    if (!saved) return;
    const next = { ...saved, [key]: !saved[key] };
    setBusy(true);
    setMessage('');
    try {
      await invoke('save_notification_preferences', { preferences: next });
      setSaved(next);
    } catch (cause) { setMessage(String(cause)); }
    finally { setBusy(false); }
  }

  return <section className="module-panel glass-surface" aria-labelledby="notifications-title">
    <h2 id="notifications-title">Notificações</h2>
    <p>Aparecem quando o SYNC está em segundo plano, sem nomes de arquivos ou computadores.</p>
    {categories.map(({ key, label, help }) => <div key={key} className="setting-row">
      <div><strong id={`notify-${key}`}>{label}</strong><p id={`notify-${key}-help`}>{help}</p></div>
      <button className="switch" type="button" role="switch" aria-checked={saved?.[key] ?? false}
        aria-labelledby={`notify-${key}`} aria-describedby={`notify-${key}-help`}
        disabled={!saved || busy} onClick={() => void toggle(key)}><span /></button>
    </div>)}
    {message && <p role="status">{message}</p>}
  </section>;
}
