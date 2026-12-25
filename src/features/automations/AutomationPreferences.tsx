import { useEffect, useState } from 'react';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { automationsApi, type Overview } from './api';
import { AddNetwork, NumberField } from './fields';

export function AutomationPreferences({ overview, busy, perform, refresh }: {
  overview: Overview; busy: boolean; perform: (work: () => Promise<Overview>, note?: string) => void; refresh: () => void;
}) {
  const { enabled, pollSecs, retentionDays, networks } = overview;
  const [seconds, setSeconds] = useState(pollSecs);
  useEffect(() => setSeconds(pollSecs), [pollSecs]);
  return <details className="module-panel glass-surface automation-preferences">
    <summary className="module-summary">Preferências <small>{enabled ? 'Ativas' : 'Pausadas'}</small></summary>
    <div className="setting-row">
      <div><h2>Automações</h2>
        <p>{enabled ? 'As regras ativas rodam sozinhas quando o gatilho acontece.' : 'Pausadas. Você ainda pode executar uma regra por aqui.'}</p></div>
      <button type="button" className="switch" role="switch" aria-checked={enabled} aria-label="Ativar automações" disabled={busy}
        onClick={() => perform(() => automationsApi.preferences(!enabled, pollSecs, retentionDays),
          enabled ? 'Automações pausadas. O que estava em execução foi cancelado.' : 'Automações ativadas.')}><span /></button>
    </div>
    <div className="setting-row preference-fields">
      <label>Guardar o histórico por
        <select value={retentionDays} disabled={busy}
          onChange={event => { const days = Number(event.target.value); perform(() => automationsApi.preferences(enabled, pollSecs, days), 'Prazo do histórico salvo.'); }}>
          {[...new Set([7, 30, 90, retentionDays])].sort((a, b) => a - b).map(days => <option key={days} value={days}>{days} dias</option>)}
        </select></label>
      <NumberField label="Verificar programas a cada (segundos)" min={5} max={300} value={seconds} onChange={setSeconds} />
      <button type="button" className="ui-button" disabled={busy || seconds === pollSecs}
        onClick={() => perform(() => automationsApi.preferences(enabled, seconds, retentionDays), 'Intervalo salvo.')}>Salvar intervalo</button>
    </div>
    <div className="setting-row preference-networks">
      <div><h2>Redes conhecidas</h2>
        <p>Servem para regras de chegar em casa ou sair. O SYNC reconhece a rede pelo roteador, sem usar localização.</p>
        {networks.length > 0 && <ul role="list">
          {networks.map(network => <li key={network.id}><PrivateText value={network.name} />
            <button type="button" className="ui-button ui-button-danger" disabled={busy} aria-label={`Excluir a rede ${maskedText(network.name)}`}
              onClick={() => perform(() => automationsApi.removeNetwork(network.id), 'Rede excluída.')}>Excluir</button></li>)}
        </ul>}
        <AddNetwork onAdded={refresh} /></div>
    </div>
  </details>;
}
