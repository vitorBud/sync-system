import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { projectDevices } from '../../core/connectivity';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native } from '../../platform/window';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { readGamesCatalog } from '../games/api';
import { memoryApi } from '../memory/api';
import { formatDateTime } from '../memory/time';
import { AutomationEditor } from './AutomationEditor';
import { AutomationHistory } from './AutomationHistory';
import { AutomationPreferences } from './AutomationPreferences';
import { automationError, automationsApi, type Overview, type Preview, type RuleView, type RunEntry } from './api';
import {
  describeConditions, describeTask, describeTrigger, draftOf, emptyDraft, noSources, taskLabels, templates, type Draft, type Sources,
} from './rules';
import { TestResult } from './TestResult';
import { onAutomationsChanged } from './useQuestions';
import './automations.css';

export type AutomationEntry = { type: 'create' } | { type: 'run'; id: string };
type Asking = { kind: 'authorize' | 'run' | 'remove'; rule: RuleView } | { kind: 'discard'; rule: { id: string; name: string } };

/** Nomes do que as regras podem usar. O que estiver indisponível vira uma lista vazia. */
function useSources(overview: Overview | undefined): Sources {
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const [local, setLocal] = useState<Pick<Sources, 'games' | 'projects' | 'folders'>>(noSources);
  useEffect(() => {
    if (!native) return;
    let active = true;
    void Promise.all([
      readGamesCatalog().then(catalog => catalog.games).catch(() => []),
      memoryApi.projects().catch(() => []),
      memoryApi.indexSources().catch(() => []),
    ]).then(([games, projects, folders]) => {
      if (active) setLocal({
        games: games.map(game => ({ id: game.id, label: game.name, process: game.processName })),
        projects: projects.map(project => ({ id: project.id, label: project.name })),
        folders: folders.filter(folder => folder.kind === 'files').map(folder => ({ id: folder.id, label: folder.label })),
      });
    });
    return () => { active = false; };
  }, []);
  return useMemo(() => {
    const devices = projectDevices(remote?.settings.computers ?? [], status?.peers ?? [])
      .flatMap(device => device.peer ? [{ id: device.peer.fingerprint, label: device.label }] : []);
    // Dois pareamentos sem nome revisado ainda precisam ser distinguíveis.
    const repeated = (label: string) => devices.filter(device => device.label === label).length > 1;
    const slot = (id: string) => (status?.peers.findIndex(peer => peer.fingerprint === id) ?? -1) + 1;
    return {
      ...local,
      devices: devices.map(device => repeated(device.label) ? { ...device, label: `${device.label} (Connect ${slot(device.id)})` } : device),
      networks: overview?.networks.map(({ id, name }) => ({ id, label: name })) ?? [],
      applications: overview?.applications.map(({ id, name }) => ({ id, label: name })) ?? [],
    };
  }, [local, remote, status, overview]);
}

export function Automations({ entry }: { entry?: AutomationEntry }) {
  const [overview, setOverview] = useState<Overview>();
  const [runs, setRuns] = useState<RunEntry[]>([]);
  const [draft, setDraft] = useState<Draft>();
  const [asking, setAsking] = useState<Asking>();
  const [test, setTest] = useState<{ id: string; digest: string; draft: Draft; preview: Preview }>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [error, setError] = useState('');
  const latest = useRef(0);
  const consumed = useRef<AutomationEntry>(undefined);
  const sources = useSources(overview);

  const load = useCallback(() => {
    const id = ++latest.current;
    void Promise.all([automationsApi.overview(), automationsApi.history().catch(() => undefined)]).then(([next, history]) => {
      if (id !== latest.current) return;
      setOverview(next);
      if (history) setRuns(history);
    }).catch(cause => { if (id === latest.current) setError(automationError(cause)); });
  }, []);

  useEffect(() => {
    load();
    const stop = onAutomationsChanged(load);
    return () => { latest.current++; stop(); };
  }, [load]);

  async function perform(work: () => Promise<Overview | void>, note?: string) {
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      const next = await work();
      if (next) { latest.current++; setOverview(next); }
      load();
      if (note) setFeedback(note);
      return true;
    } catch (cause) {
      setError(automationError(cause));
      return false;
    } finally { setBusy(false); }
  }

  useEffect(() => {
    if (!feedback) return;
    const timer = window.setTimeout(() => setFeedback(''), 8_000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  const start = (rule: RuleView, confirmed: boolean) =>
    perform(() => automationsApi.run(rule.id, confirmed), 'Execução iniciada. O resultado aparece no histórico.');
  const requestRun = (rule: RuleView) => {
    if (rule.sensitive.length) setAsking({ kind: 'run', rule });
    else void start(rule, false);
  };

  // Pedido vindo da central de comandos. Vale uma vez, depois que as regras carregam.
  useEffect(() => {
    if (!entry || !overview || entry === consumed.current) return;
    consumed.current = entry;
    if (entry.type === 'create') { setDraft(emptyDraft()); return; }
    const rule = overview.rules.find(item => item.id === entry.id);
    if (rule) requestRun(rule);
    else setError('Esta automação não existe mais.');
  }, [entry, overview]);

  function toggle(rule: RuleView) {
    if (!rule.enabled && rule.missing.length) setAsking({ kind: 'authorize', rule });
    else void perform(() => automationsApi.enable(rule.id, !rule.enabled), rule.enabled ? 'Automação desativada.' : 'Automação ativada.');
  }

  async function saved(id: string, activate: boolean) {
    const next = await automationsApi.overview();
    const rule = next.rules.find(item => item.id === id);
    latest.current++;
    setOverview(next);
    setDraft(undefined);
    setTest(undefined);
    setError('');
    if (!activate || !rule || rule.enabled) { setFeedback('Automação salva.'); load(); return; }
    if (rule.missing.length) {
      setFeedback('Automação salva e desativada até você autorizar.');
      setAsking({ kind: 'authorize', rule });
    } else await perform(() => automationsApi.enable(id, true), 'Automação salva e ativa.');
  }

  const edit = (next: Draft) => { setFeedback(''); setError(''); setDraft(next); };
  const card = (rule: RuleView): ReactNode => {
    const running = overview?.running.find(item => item.rule === rule.id);
    const manual = rule.trigger.type === 'manual';
    const shown = test?.id === rule.id && test.digest === rule.digest ? test : undefined;
    const impossible = !overview?.canShutDown && rule.steps.some(step => step.task.type === 'shutdown');
    return <section key={rule.id} className="module-panel glass-surface automation-rule" aria-label={maskedText(rule.name)}>
      <div className="device-heading">
        <h2><PrivateText value={rule.name} /></h2>
        {!manual && <button type="button" className="switch" role="switch" aria-checked={rule.enabled} aria-label={`Ativar ${maskedText(rule.name)}`}
          disabled={busy} onClick={() => toggle(rule)}><span /></button>}
      </div>
      {running && <p className="rule-running" role="status"><span className="motion-loading">Executando a ação {running.step + 1} de {running.total}…</span>
        <button type="button" className="ui-button" onClick={() => void perform(() => automationsApi.cancel(running.run), 'Cancelamento pedido.')}>Cancelar execução</button></p>}
      {!manual && rule.missing.length > 0 && <p className="module-note">Falta sua autorização para: {rule.missing.map(index => taskLabels[rule.steps[index].task.type].toLowerCase()).join(', ')}.</p>}
      {impossible && <p className="module-note">Desligar por automação só funciona no Windows.</p>}
      {rule.enabled && rule.skipped && <p className="module-note">O gatilho aconteceu em {formatDateTime(rule.skipped.atUtcMs)}, mas {rule.skipped.unknown
        ? 'uma condição não pôde ser conferida.' : 'as condições não valiam.'}</p>}
      <ol className="automation-flow" aria-label={'Sequência de ' + maskedText(rule.name)}>
        <li><small>Gatilho</small><span><PrivateText value={describeTrigger(rule.trigger, sources)} /></span></li>
        {rule.conditions.length > 0 && <li><small>Condições</small><span><PrivateText value={describeConditions(rule.conditions, sources)} /></span></li>}
        {rule.steps.map((step, index) => <li key={index} data-running={running?.step === index || undefined}>
          <small>Ação {index + 1}</small><span><PrivateText value={describeTask(step.task, sources)} /></span></li>)}
      </ol>
      {shown && <TestResult draft={shown.draft} preview={shown.preview} sources={sources} />}
      <div className="device-actions">
        <button type="button" className="ui-button ui-button-primary" disabled={busy || !!running} onClick={() => requestRun(rule)}>Executar agora</button>
        <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async () => {
          const value = draftOf(rule);
          setTest({ id: rule.id, digest: rule.digest, draft: value, preview: await automationsApi.preview(value) });
        })}>Testar sem executar</button>
        <button type="button" className="ui-button" disabled={busy} onClick={() => edit(draftOf(rule))}>Editar</button>
        <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => setAsking({ kind: 'remove', rule })}>Excluir</button>
      </div>
    </section>;
  };

  const none = overview && !overview.rules.length && !overview.preserved.length;
  return <div className="module automations-view">
    <header className="module-header"><h1>Automações</h1>
      <button className="ui-button ui-button-primary" type="button" disabled={!native || busy || !overview || !!draft}
        onClick={() => edit(emptyDraft())}><Icon name="add" /> Nova regra</button>
    </header>

    {error && <p className="control-feedback" role="alert"><PrivateText value={error} />
      {!overview && <> <button type="button" className="ui-button" onClick={() => { setError(''); load(); }}>Tentar de novo</button></>}</p>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para configurar automações.</p>}
    {!overview && !error && <p className="module-note motion-loading" role="status">Carregando automações…</p>}

    {overview && draft && <AutomationEditor key={draft.id ?? draft.name} draft={draft} sources={sources} canShutDown={overview.canShutDown}
      onCancel={() => setDraft(undefined)} onSaved={saved} refresh={load} />}

    {overview && !draft && <>
      {native && !overview.enabled && overview.rules.length > 0 && <p className="module-note">As automações estão pausadas. Reative em Preferências.</p>}
      {none && <section className="module-empty">
        <h2>Nenhuma automação cadastrada</h2>
        {native && <p>Comece por um modelo ou use Nova regra. Nada roda antes de você revisar e ativar.</p>}
      </section>}
      {overview.rules.map(card)}

      {native && <details className="module-panel glass-surface" open={none || undefined}>
        <summary className="module-summary">Modelos prontos</summary>
        <ul className="template-list" role="list">
          {templates.map(template => <li key={template.id}>
            <h3>{template.title}</h3><p>{template.detail}</p>
            <button type="button" className="ui-button" aria-label={`Usar o modelo ${template.title}`}
              onClick={() => edit(template.build(sources))}>Usar modelo</button>
          </li>)}
        </ul>
      </details>}

      {overview.preserved.length > 0 && <section className="module-panel glass-surface" aria-labelledby="preserved-title">
        <h2 id="preserved-title">Regras de outra versão</h2>
        <p>Esta versão do SYNC não entende estas regras por completo, então elas não são executadas. Elas continuam guardadas e voltam a funcionar numa versão compatível.</p>
        {overview.preserved.map(rule => <div key={rule.id} className="setting-row spaced">
          <div><h2><PrivateText value={rule.name} /></h2><p>Desativada</p></div>
          <button className="ui-button ui-button-danger" type="button" disabled={busy} aria-label={`Excluir ${maskedText(rule.name)}`}
            onClick={() => setAsking({ kind: 'discard', rule })}>Excluir</button>
        </div>)}
      </section>}

      <AutomationHistory runs={runs} retentionDays={overview.retentionDays} onCleared={() => { setRuns([]); load(); }} />
      {native && <AutomationPreferences overview={overview} busy={busy} refresh={load} perform={(work, note) => void perform(work, note)} />}
    </>}

    {asking && <Ask key={asking.kind + asking.rule.id} asking={asking} sources={sources} onClose={() => setAsking(undefined)}
      act={() => {
        const { rule } = asking;
        switch (asking.kind) {
          case 'authorize': return perform(() => automationsApi.authorize(rule.id, asking.rule.digest), 'Automação autorizada e ativa.');
          case 'run': return start(asking.rule, true);
          case 'remove': return perform(() => automationsApi.remove(rule.id), 'Automação excluída.');
          case 'discard': return perform(() => automationsApi.discard(rule.id), 'Regra excluída.');
        }
      }} />}
  </div>;
}

const questions = {
  authorize: { title: 'Autorizar ações sensíveis', confirm: 'Autorizar e ativar' },
  run: { title: 'Executar agora', confirm: 'Executar agora' },
  remove: { title: 'Excluir automação', confirm: 'Excluir' },
  discard: { title: 'Excluir regra guardada', confirm: 'Excluir' },
};

function Ask({ asking, sources, onClose, act }: {
  asking: Asking; sources: Sources; onClose: () => void; act: () => Promise<boolean>;
}) {
  const [busy, setBusy] = useState(false);
  const { title, confirm } = questions[asking.kind];
  const deleting = asking.kind === 'remove' || asking.kind === 'discard';
  const name = <b><PrivateText value={asking.rule.name} /></b>;
  return <Dialog title={title} busy={busy} onCancel={onClose}>
    {close => <>
      {deleting ? <p>{name} será apagada deste computador. Isso não pode ser desfeito.</p> : <>
        <p>{asking.kind === 'authorize' ? <>{name} vai fazer isto sozinha sempre que o gatilho acontecer e as condições valerem:</>
          : <>{name} vai rodar agora, sem conferir gatilho nem condições, e inclui:</>}</p>
        <ul className="sensitive-steps">
          {asking.rule.sensitive.map(index => <li key={index}><PrivateText value={describeTask(asking.rule.steps[index].task, sources)} /></li>)}
        </ul>
        {asking.kind === 'authorize' && <>
          <p>Gatilho: <PrivateText value={describeTrigger(asking.rule.trigger, sources)} />.</p>
          <p>Se você mudar o que a regra faz, o SYNC pede a autorização de novo.</p>
        </>}
      </>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="button" className={'ui-button ' + (deleting ? 'ui-button-danger' : 'ui-button-primary')} disabled={busy}
          onClick={async () => { setBusy(true); await act(); setBusy(false); close(onClose); }}>{confirm}</button>
      </div>
    </>}
  </Dialog>;
}
