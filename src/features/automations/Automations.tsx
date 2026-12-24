import { useEffect, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native, windowsDesktop } from '../../platform/window';
import { readGamesCatalog, type GameEntry } from '../games/api';
import {
  discardPreservedRule, readAutomationConfig, readAutomationLogs, readPreservedRules, runAutomationRule, saveAutomationConfig,
  type AutomationConfig, type AutomationLogEntry, type AutomationRule, type AutomationStep, type PreservedRule, type Trigger,
} from './api';

function describeTrigger(t: Trigger): string {
  switch (t.type) {
    case 'manual': return 'Execução manual';
    case 'app_startup': return 'Ao abrir o Sync System';
    case 'schedule': return `Todo dia às ${String(t.hour).padStart(2, '0')}:${String(t.minute).padStart(2, '0')}`;
    case 'game_started': return `Ao abrir ${t.process_name}`;
    case 'game_stopped': return `Ao fechar ${t.process_name}`;
  }
}

function describeStep(s: AutomationStep, games: GameEntry[]): string {
  switch (s.type) {
    case 'wake_gamer_pc': return 'Acordar PC gamer';
    case 'launch_game': {
      const found = games.find(g => g.id === s.game_id);
      return found ? `Abrir ${found.name}` : 'Abrir jogo indisponível';
    }
    case 'delay': return `Esperar ${s.seconds}s`;
    case 'shutdown_local_pc': return 'Desligar este PC';
  }
}

function emptyRule(): AutomationRule {
  return {
    id: `rule-${Date.now()}`,
    name: '',
    enabled: true,
    trigger: { type: 'manual' },
    steps: [],
  };
}

/** Gatilhos que dependem da lista de processos, disponível só no Windows. O horário diário
 * funciona também no macOS. */
function windowsTrigger(trigger: Trigger['type']) {
  return trigger === 'game_started' || trigger === 'game_stopped';
}

export function Automations() {
  const [config, setConfig] = useState<AutomationConfig | null>(null);
  const [logs, setLogs] = useState<AutomationLogEntry[]>([]);
  const [games, setGames] = useState<GameEntry[]>([]);
  const [editing, setEditing] = useState<AutomationRule | null>(null);
  const [newStepType, setNewStepType] = useState<AutomationStep['type']>('wake_gamer_pc');
  const [newStepGameId, setNewStepGameId] = useState('');
  const [newStepDelay, setNewStepDelay] = useState(3);
  const [preserved, setPreserved] = useState<PreservedRule[]>([]);
  const [discarding, setDiscarding] = useState<PreservedRule | null>(null);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [error, setError] = useState('');

  async function loadAll() {
    setBusy(true);
    setError('');
    try {
      const [cfg, logList, gamesCat, kept] = await Promise.all([
        readAutomationConfig(),
        readAutomationLogs(),
        readGamesCatalog().catch(() => ({ games: [], scanFolders: [], scannedAt: 0 })),
        readPreservedRules(),
      ]);
      setConfig(cfg);
      setLogs(logList);
      setPreserved(kept);
      setGames(gamesCat.games);
      if (gamesCat.games.length > 0 && !newStepGameId) {
        setNewStepGameId(gamesCat.games[0].id);
      }
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    void loadAll();
    if (!native) return;
    let mounted = true;
    let unlisten: (() => void) | undefined;
    void import('@tauri-apps/api/event').then(async ({ listen }) => {
      const unsubscribe = await listen<AutomationLogEntry>('automation:log', event => {
        if (mounted) setLogs(prev => [event.payload, ...prev].slice(0, 30));
      });
      if (mounted) unlisten = unsubscribe;
      else unsubscribe();
    }).catch(() => {});
    return () => { mounted = false; unlisten?.(); };
  }, []);

  async function persist(next: AutomationConfig, note?: string) {
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      await saveAutomationConfig(next);
      setConfig(next);
      if (note) setFeedback(note);
      return true;
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function executeRule(rule: AutomationRule) {
    const needsConfirm = Boolean(config?.confirmDestructive)
      && rule.steps.some(s => s.type === 'shutdown_local_pc');
    if (needsConfirm && !window.confirm(`A rotina "${rule.name}" inclui desligar este PC. Confirmar execução?`)) {
      return;
    }
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      const entry = await runAutomationRule(rule.id, needsConfirm);
      setLogs(prev => [entry, ...prev].slice(0, 30));
      setFeedback(entry.success ? `Rotina executada: ${entry.summary}` : entry.summary);
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
    } finally {
      setBusy(false);
    }
  }

  async function discard(rule: PreservedRule) {
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      setPreserved(await discardPreservedRule(rule.id));
      setFeedback('Regra excluída.');
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
    } finally {
      setBusy(false);
    }
  }

  function addStepToEditing() {
    if (!editing || (!windowsDesktop && newStepType === 'shutdown_local_pc')) return;
    let step: AutomationStep;
    switch (newStepType) {
      case 'wake_gamer_pc': step = { type: 'wake_gamer_pc' }; break;
      case 'launch_game':
        if (!newStepGameId) return;
        step = { type: 'launch_game', game_id: newStepGameId };
        break;
      case 'delay': step = { type: 'delay', seconds: Math.max(1, Math.min(300, newStepDelay)) }; break;
      case 'shutdown_local_pc': step = { type: 'shutdown_local_pc' }; break;
    }
    setEditing({ ...editing, steps: [...editing.steps, step] });
  }

  function saveEditedRule(e: React.FormEvent) {
    e.preventDefault();
    if (!config || !editing) return;
    const clean = { ...editing, name: editing.name.trim() };
    const exists = config.rules.some(r => r.id === clean.id);
    const rules = exists
      ? config.rules.map(r => (r.id === clean.id ? clean : r))
      : [...config.rules, clean];
    void persist({ ...config, rules }, 'Automação salva.').then(saved => { if (saved) setEditing(null); });
  }

  return <div className="module automations-view">
    <header className="module-header"><h1>Automações</h1>
      <button className="ui-button ui-button-primary" type="button" disabled={!native || busy || !config}
        onClick={() => setEditing(emptyRule())}><Icon name="add" /> Nova regra</button>
    </header>

    {error && <p className="control-feedback" role="alert">{maskedText(error)}</p>}
    {feedback && <p className="control-feedback" role="status">{maskedText(feedback)}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para configurar automações.</p>}
    {native && !windowsDesktop && <p className="module-note">Detecção de jogos em execução e desligamento local estão disponíveis no Windows. O início com o sistema fica em Configurações.</p>}
    {!config && busy && <p className="module-note motion-loading" role="status">Carregando automações…</p>}

    {config && <details className="module-panel glass-surface automation-preferences">
      <summary className="module-summary">Configurações do motor <small>{config.enabled ? 'Ativo' : 'Pausado'}</small></summary>
      <div className="setting-row">
        <div>
          <h2>Motor de automação</h2>
          <p>{config.enabled ? 'Gatilhos automáticos disponíveis estão ativos.' : 'Apenas execuções manuais.'}</p>
        </div>
        <button className="switch" role="switch" aria-checked={config.enabled} aria-label="Ativar automações" disabled={!native || busy}
          onClick={() => void persist({ ...config, enabled: !config.enabled }, !config.enabled ? 'Automações ativadas.' : 'Automações pausadas.')}>
          <span />
        </button>
      </div>

      <div className="setting-row spaced">
        <div>
          <h2>Confirmar desligamento</h2>
          <p>Bloqueia desligamento automático sem confirmação.</p>
        </div>
        <button className="switch" role="switch" aria-checked={config.confirmDestructive} aria-label="Confirmar desligamento" disabled={!native || busy}
          onClick={() => void persist({ ...config, confirmDestructive: !config.confirmDestructive })}>
          <span />
        </button>
      </div>

      <label className="inline-interval">
        <span>Checagem automática (seg)</span>
        <input type="number" min={5} max={300} disabled={!native || busy} value={config.pollIntervalSecs}
          onChange={e => setConfig({ ...config, pollIntervalSecs: Number(e.target.value) })}
          onBlur={() => void persist(config)} />
      </label>
    </details>}

    {editing && <section className="module-panel glass-surface motion-enter">
      <h2>{config?.rules.some(r => r.id === editing.id) ? 'Editar automação' : 'Nova automação'}</h2>
      <form className="device-settings" onSubmit={saveEditedRule}>
        <label>Nome da rotina<input required disabled={busy} value={editing.name} placeholder="Ex.: Acordar PC pela manhã"
          onChange={e => setEditing({ ...editing, name: e.target.value })} /></label>

        <label>Gatilho (quando disparar)
          <select disabled={busy} value={editing.trigger.type} onChange={e => {
            const type = e.target.value as Trigger['type'];
            if (type === 'manual') setEditing({ ...editing, trigger: { type } });
            else if (type === 'app_startup') setEditing({ ...editing, trigger: { type } });
            else if (type === 'schedule') setEditing({ ...editing, trigger: { type, hour: 22, minute: 0 } });
            else if (type === 'game_started') setEditing({ ...editing, trigger: { type, process_name: games.find(g => g.processName)?.processName ?? '' } });
            else if (type === 'game_stopped') setEditing({ ...editing, trigger: { type, process_name: games.find(g => g.processName)?.processName ?? '' } });
          }}>
            <option value="manual">Manual (botão 1-clique)</option>
            <option value="app_startup">Ao iniciar o Sync System</option>
            <option value="schedule">Horário diário</option>
            <option value="game_started" disabled={!windowsDesktop && editing.trigger.type !== 'game_started'}>Quando um jogo abrir</option>
            <option value="game_stopped" disabled={!windowsDesktop && editing.trigger.type !== 'game_stopped'}>Quando um jogo fechar</option>
          </select>
        </label>

        {editing.trigger.type === 'schedule' && <div className="inline-time">
          <label>Hora<input type="number" min={0} max={23} value={editing.trigger.hour}
            onChange={e => setEditing({ ...editing, trigger: { type: 'schedule', hour: Number(e.target.value), minute: editing.trigger.type === 'schedule' ? editing.trigger.minute : 0 } })} /></label>
          <label>Minuto<input type="number" min={0} max={59} value={editing.trigger.minute}
            onChange={e => setEditing({ ...editing, trigger: { type: 'schedule', hour: editing.trigger.type === 'schedule' ? editing.trigger.hour : 0, minute: Number(e.target.value) } })} /></label>
        </div>}

        {(editing.trigger.type === 'game_started' || editing.trigger.type === 'game_stopped') && (
          <label>Executável do jogo (ex: eldenring.exe)
            <input required value={editing.trigger.process_name} placeholder="nome_do_jogo.exe"
              onChange={e => setEditing({ ...editing, trigger: { type: editing.trigger.type as 'game_started' | 'game_stopped', process_name: e.target.value } })} />
          </label>
        )}

        <div className="steps-builder">
          <ol className="automation-flow" aria-label="Sequência da automação">
            <li><small>Gatilho</small><span>{describeTrigger(editing.trigger)}</span></li>
            {editing.steps.map((step, idx) => (
              <li key={idx}><small>Ação {idx + 1}</small><span>{describeStep(step, games)}</span>
                <button className="icon-button ui-button-danger" type="button" disabled={busy} aria-label={`Remover ação ${idx + 1}`}
                  onClick={() => setEditing({ ...editing, steps: editing.steps.filter((_, i) => i !== idx) })}><Icon name="close" /></button>
              </li>
            ))}
            <li><small>Finalização</small></li>
          </ol>
          <div className="inline-input">
            <select value={newStepType} onChange={e => setNewStepType(e.target.value as AutomationStep['type'])}>
              <option value="wake_gamer_pc">Acordar PC gamer</option>
              <option value="launch_game">Abrir jogo do PC</option>
              <option value="delay">Pausa (segundos)</option>
              <option value="shutdown_local_pc" disabled={!windowsDesktop}>Desligar este PC</option>
            </select>
            <button className="ui-button" type="button" disabled={busy} onClick={addStepToEditing}>+ Ação</button>
          </div>
          {newStepType === 'launch_game' && (
            <select value={games.length ? String(games.findIndex(game => game.id === newStepGameId)) : ''}
              onChange={e => setNewStepGameId(games[Number(e.target.value)]?.id ?? '')}>
              {games.length === 0 ? <option value="">Nenhum jogo carregado</option>
                : games.map((game, index) => <option key={game.id} value={index}>{maskedText(game.name)}</option>)}
            </select>
          )}
          {newStepType === 'delay' && (
            <label>Segundos de pausa<input type="number" min={1} max={300} value={newStepDelay} onChange={e => setNewStepDelay(Number(e.target.value))} /></label>
          )}
        </div>

        <div className="device-actions">
          <button className="ui-button ui-button-primary" type="submit" disabled={busy || !editing.name.trim() || editing.steps.length === 0}>Salvar regra</button>
          <button className="ui-button" type="button" disabled={busy} onClick={() => setEditing(null)}>Cancelar</button>
        </div>
      </form>
    </section>}

    {config && config.rules.length === 0 && preserved.length === 0 && !editing && <section className="module-empty">
      <h2>Nenhuma automação cadastrada</h2>
      {native && <p>Use Nova regra para escolher um gatilho e montar a sequência de ações.</p>}
    </section>}

    {config?.rules.map(rule => <section key={rule.id} className="module-panel glass-surface automation-rule">
      <div className="device-heading">
        <h2><PrivateText value={rule.name} /></h2>
        <button className="switch" role="switch" aria-checked={rule.enabled} aria-label={`Ativar ${maskedText(rule.name)}`} disabled={!native || busy}
          onClick={() => void persist({ ...config, rules: config.rules.map(r => (r.id === rule.id ? { ...r, enabled: !r.enabled } : r)) })}>
          <span />
        </button>
      </div>
      {!windowsDesktop && windowsTrigger(rule.trigger.type) && <p className="module-note">Gatilho automático disponível no Windows.</p>}
      <ol className="automation-flow" aria-label={'Sequência de ' + maskedText(rule.name)}>
        <li><small>Gatilho</small><span><PrivateText value={describeTrigger(rule.trigger)} /></span></li>
        {rule.steps.map((step, index) => <li key={index}><small>Ação {index + 1}</small><span><PrivateText value={describeStep(step, games)} /></span></li>)}
        <li><small>Finalização</small></li>
      </ol>
      <div className="device-actions">
        <button className="ui-button ui-button-primary" disabled={!native || busy || (!windowsDesktop && rule.steps.some(step => step.type === 'shutdown_local_pc'))}
          title={!windowsDesktop && rule.steps.some(step => step.type === 'shutdown_local_pc') ? 'A rotina inclui desligamento local, disponível no Windows.' : undefined}
          onClick={() => void executeRule(rule)}>Executar agora</button>
        <button className="ui-button" type="button" disabled={!native || busy} onClick={() => setEditing(rule)}>Editar</button>
        <button className="ui-button ui-button-danger" disabled={!native || busy} onClick={() => void persist({ ...config, rules: config.rules.filter(r => r.id !== rule.id) }, 'Automação removida.')}>Excluir</button>
      </div>
    </section>)}

    {preserved.length > 0 && <section className="module-panel glass-surface" aria-labelledby="preserved-title">
      <h2 id="preserved-title">Regras de outra versão</h2>
      <p>Esta versão do SYNC não entende estas regras por completo, então elas não são executadas. Elas continuam guardadas e voltam a funcionar numa versão compatível.</p>
      {preserved.map(rule => <div key={rule.id} className="setting-row spaced">
        <div><h2><PrivateText value={rule.name} /></h2><p>Desativada</p></div>
        <button className="ui-button ui-button-danger" type="button" disabled={busy} aria-label={`Excluir ${maskedText(rule.name)}`}
          onClick={() => setDiscarding(rule)}>Excluir</button>
      </div>)}
    </section>}

    {discarding && <Dialog title="Excluir regra guardada" busy={busy} onCancel={() => setDiscarding(null)}>
      {close => <>
        <p>A regra <PrivateText value={discarding.name} /> será apagada deste computador. Isso não pode ser desfeito.</p>
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={busy}
            onClick={() => void discard(discarding).then(() => close(() => setDiscarding(null)))}>Excluir</button>
        </div>
      </>}
    </Dialog>}

    {logs.length > 0 && <section className="module-panel glass-surface">
      <h2>Histórico recente</h2>
      <div className="logs-list">
        {logs.slice(0, 6).map((entry, idx) => (
          <div key={`${entry.timestamp}-${idx}`} className="log-row" data-success={entry.success}>
            <strong><PrivateText value={entry.ruleName} /></strong> · <span>{entry.success ? 'Concluída' : 'Falhou'} · <PrivateText value={entry.triggerLabel} /></span>
            <small>{new Date(entry.timestamp).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })} · {maskedText(entry.summary)}</small>
          </div>
        ))}
      </div>
    </section>}
  </div>;
}
