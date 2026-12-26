import { useState } from 'react';
import { invoke } from '../../platform/invoke.ts';
import { formatDateTime } from '../memory/time';
import { actionOrigins, actionResults, type ActionEntry } from './actionText';

/** O que o SYNC executou neste computador. Não guarda alvo, nome nem conteúdo. */
export function ActionLog() {
  const [entries, setEntries] = useState<ActionEntry[]>();
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);

  async function run(task: () => Promise<void>) {
    setBusy(true);
    setMessage('');
    try { await task(); }
    catch { setMessage('O registro de ações está indisponível. As ações confirmadas por você continuam funcionando.'); }
    finally { setBusy(false); }
  }
  const load = () => run(async () => setEntries(await invoke<ActionEntry[]>('action_audit')));

  return <details className="module-panel glass-surface action-log" onToggle={event => {
    if (event.currentTarget.open) void load();
  }}>
    <summary className="module-summary">Registro de ações</summary>
    <p>Mostra o que foi feito e quem pediu, sem guardar destinos, nomes ou conteúdo. Fica só neste computador, por até 90 dias.</p>
    {entries && (entries.length ? <div className="logs-list">
      {entries.map(entry => <div key={entry.id} className="log-row" data-success={entry.result === 'completed' || entry.result === 'requested'}>
        <strong>{entry.title}</strong> · <span>{actionResults[entry.result] ?? 'Sem resultado'}</span>
        <small>{formatDateTime(entry.atUtcMs)} · {actionOrigins[entry.origin] ?? 'Origem desconhecida'}</small>
      </div>)}
    </div> : <p>Nenhuma ação registrada.</p>)}
    {message && <p role="status">{message}</p>}
    <div className="action-log-buttons">
      <button className="ui-button" type="button" disabled={busy} onClick={() => void load()}>Atualizar registro</button>
      {!!entries?.length && <button className="ui-button" type="button" disabled={busy} onClick={() => void run(async () => {
        await invoke('clear_action_audit');
        setEntries([]);
        setMessage('Registro apagado.');
      })}>Apagar registro</button>}
    </div>
  </details>;
}
