import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatDateTime } from '../memory/time';
import { automationError, automationsApi, type RunEntry } from './api';
import { runStates, stepStates, taskLabels, tone, triggerLabels } from './rules';

const lookup = (labels: Record<string, string>, key: string, fallback: string) => labels[key] ?? fallback;

export function AutomationHistory({ runs, retentionDays, onCleared }: { runs: RunEntry[]; retentionDays: number; onCleared: () => void }) {
  const [all, setAll] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  if (!runs.length) return null;
  return <section className="module-panel glass-surface" aria-labelledby="automation-history-title">
    <div className="device-heading">
      <h2 id="automation-history-title">Histórico</h2>
      <button type="button" className="ui-button" onClick={() => { setError(''); setClearing(true); }}>Apagar histórico</button>
    </div>
    <p>Fica neste computador por {retentionDays} dias.</p>
    {(all ? runs : runs.slice(0, 6)).map(run => <details key={run.id} className="log-row" data-tone={tone(run.state)}>
      <summary>
        <strong><PrivateText value={run.name} /></strong>
        <span>{lookup(runStates, run.state, 'Resultado desconhecido')}</span>
        <small>{formatDateTime(run.startedAtUtcMs)} · {lookup(triggerLabels, run.cause, 'Gatilho desconhecido')}</small>
      </summary>
      {run.steps.length ? <ol>
        {run.steps.map((step, index) => <li key={index} data-tone={tone(step.state)}>
          {lookup(taskLabels, step.task, 'Ação desconhecida')} <span>{lookup(stepStates, step.state, 'Resultado desconhecido')}</span>
          {step.attempts > 1 && <small> após {step.attempts} tentativas</small>}
          {step.message && <small><PrivateText value={step.message} /></small>}
        </li>)}
      </ol> : <p>{run.state === 'running' ? 'Ainda sem ação terminada.' : 'Nenhuma ação rodou.'}</p>}
    </details>)}
    {runs.length > 6 && <button type="button" className="ui-button" aria-expanded={all} onClick={() => setAll(value => !value)}>
      {all ? 'Mostrar menos' : `Mostrar mais ${runs.length - 6}`}</button>}
    {clearing && <Dialog title="Apagar o histórico das automações" busy={busy} onCancel={() => setClearing(false)}>
      {close => <>
        <p>Os resultados guardados neste computador serão apagados. As regras continuam como estão. Isso não pode ser desfeito.</p>
        {error && <p role="alert">{error}</p>}
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={async () => {
            setBusy(true);
            try { await automationsApi.clearHistory(); close(() => { setClearing(false); onCleared(); }); }
            catch (cause) { setError(automationError(cause)); }
            finally { setBusy(false); }
          }}>Apagar</button>
        </div>
      </>}
    </Dialog>}
  </section>;
}
