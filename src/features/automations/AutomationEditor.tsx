import { useEffect, useLayoutEffect, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { automationError, automationsApi, type Preview } from './api';
import { ConditionFields, NumberField, TaskFields, TriggerFields } from './fields';
import { TestResult } from './TestResult';
import {
  conditionProblem, describeCondition, describeConditions, describeTask, describeTrigger, LIMITS, moved, newCondition, newStep, newTask, taskLabels,
  taskProblem, triggerProblem, type Condition, type Draft, type Sources, type Step, type Task,
} from './rules';

type Editing = Omit<Draft, 'steps'> & { steps: { key: number; step: Step }[] };

const editing = (draft: Draft): Editing => ({ ...draft, steps: draft.steps.map((step, key) => ({ key, step })) });
const finished = (draft: Editing): Draft => ({ ...draft, name: draft.name.trim(), steps: draft.steps.map(item => item.step) });

function Node({ kind, text, problem, open, onToggle, actions, children, id }: {
  id: string; kind: string; text: string; problem?: string; open: boolean; onToggle: () => void; actions?: ReactNode; children: ReactNode;
}) {
  return <li data-open={open || undefined} data-node={id}>
    <div className="flow-head">
      <button type="button" className="flow-toggle" aria-expanded={open} onClick={onToggle}>
        <small>{kind}</small><span>{text}</span>
        {problem && <em>{problem}</em>}
        <Icon name="chevron" />
      </button>
      {actions}
    </div>
    {open && <div className="flow-body motion-enter">{children}</div>}
  </li>;
}

export function AutomationEditor({ draft: initial, sources, canShutDown, onCancel, onSaved, refresh }: {
  draft: Draft; sources: Sources; canShutDown: boolean;
  onCancel: () => void;
  /** `activate` pede para ligar a regra, com a autorização que faltar. */
  onSaved: (id: string, activate: boolean) => Promise<void>;
  refresh: () => void;
}) {
  const [draft, setDraft] = useState(() => editing(initial));
  const [open, setOpen] = useState<string | undefined>('trigger');
  const [adding, setAdding] = useState<Task['type']>('notify');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [announced, setAnnounced] = useState('');
  const [test, setTest] = useState<{ draft: Draft; preview: Preview }>();
  const nextKey = useRef(initial.steps.length);
  const list = useRef<HTMLOListElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const focus = useRef<string>(undefined);

  useEffect(() => { heading.current?.focus(); }, []);
  useLayoutEffect(() => {
    if (!focus.current) return;
    const node = list.current?.querySelector<HTMLElement>(`[data-node="${focus.current}"] .flow-toggle`);
    focus.current = undefined;
    node?.focus();
  });

  function change(next: Partial<Editing>) {
    setDraft(current => ({ ...current, ...next }));
    // O teste mostrado vale só para a regra que foi testada.
    setTest(undefined);
    setError('');
  }
  const toggle = (id: string) => setOpen(current => current === id ? undefined : id);
  const { trigger, conditions, steps } = draft;

  function changeStep(key: number, next: Partial<Step>) {
    change({ steps: steps.map(item => item.key === key ? { ...item, step: { ...item.step, ...next } } : item) });
  }
  function moveStep(from: number, to: number) {
    focus.current = 'step-' + steps[from].key;
    change({ steps: moved(steps, from, to) });
    setAnnounced(`Ação movida para a posição ${to + 1}.`);
  }
  function removeStep(index: number) {
    const rest = steps.filter((_, position) => position !== index);
    const next = rest[Math.min(index, rest.length - 1)];
    focus.current = next ? 'step-' + next.key : 'conditions';
    change({ steps: rest });
    setAnnounced('Ação removida.');
  }
  function addStep() {
    const key = nextKey.current++;
    change({ steps: [...steps, { key, step: newStep(newTask(adding, sources)) }] });
    setOpen('step-' + key);
    focus.current = 'step-' + key;
  }
  function changeGroup(group: number, next: Condition[]) {
    change({ conditions: conditions.flatMap((items, index) => index !== group ? [items] : next.length ? [next] : []) });
  }

  /** O primeiro ponto que falta, aberto para a pessoa completar. */
  function firstProblem(): string | undefined {
    const problem = triggerProblem(trigger);
    if (problem) { setOpen('trigger'); return problem; }
    const condition = conditions.flat().map(conditionProblem).find(Boolean);
    if (condition) { setOpen('conditions'); return condition; }
    if (!steps.length) return 'Acrescente ao menos uma ação.';
    for (const { key, step } of steps) {
      const missing = taskProblem(step.task, trigger);
      if (missing) { setOpen('step-' + key); return missing; }
    }
  }

  async function perform(work: (draft: Draft) => Promise<void>) {
    const problem = firstProblem();
    if (problem) { setError(problem); return; }
    setBusy(true);
    setError('');
    try { await work(finished(draft)); }
    catch (cause) { setError(automationError(cause)); }
    finally { setBusy(false); }
  }
  const save = (activate: boolean) => {
    if (!draft.name.trim()) { setError('Dê um nome à automação.'); return; }
    void perform(async value => onSaved(await automationsApi.save(value), activate));
  };
  function submit(event: FormEvent) {
    event.preventDefault();
    save(trigger.type !== 'manual');
  }
  const total = conditions.flat().length;

  return <section className="module-panel glass-surface motion-enter automation-editor" aria-labelledby="automation-editor-title">
    <h2 id="automation-editor-title" ref={heading} tabIndex={-1}>{initial.id ? 'Editar automação' : 'Nova automação'}</h2>
    <form onSubmit={submit} noValidate>
      <div className="flow-fields">
        <label>Nome<input value={draft.name} maxLength={80} placeholder="Ligar o PC ao chegar em casa"
          onChange={event => change({ name: event.target.value })} /></label>
        <NumberField label="Limite por hora" min={1} max={60} value={draft.perHour} onChange={perHour => change({ perHour })} />
      </div>
      <ol className="automation-flow" aria-label="Sequência da automação" ref={list}>
        <Node id="trigger" kind="Gatilho" text={describeTrigger(trigger, sources)} problem={triggerProblem(trigger)}
          open={open === 'trigger'} onToggle={() => toggle('trigger')}>
          <div className="flow-fields">
            <TriggerFields trigger={trigger} sources={sources} refresh={refresh} onChange={next => change({ trigger: next })} />
          </div>
        </Node>
        <Node id="conditions" kind="Condições" text={total ? describeConditions(conditions, sources) : 'Nenhuma, roda sempre'}
          problem={conditions.flat().map(conditionProblem).find(Boolean)} open={open === 'conditions'} onToggle={() => toggle('conditions')}>
          {trigger.type === 'manual' && <p>As condições só valem quando um gatilho automático dispara a regra.</p>}
          {conditions.map((group, groupIndex) => <fieldset key={groupIndex} className="condition-group">
            <legend>{groupIndex ? 'Ou todas estas' : conditions.length > 1 ? 'Todas estas' : 'Todas precisam valer'}</legend>
            {group.map((condition, index) => <div key={index} className="condition-row">
              <div className="flow-fields">
                <ConditionFields condition={condition} sources={sources} refresh={refresh}
                  onChange={next => changeGroup(groupIndex, group.map((item, position) => position === index ? next : item))} />
              </div>
              <button type="button" className="icon-button ui-button-danger" aria-label={`Remover condição: ${conditionProblem(condition) ? 'incompleta' : describeCondition(condition, sources)}`}
                onClick={() => { focus.current = 'conditions'; changeGroup(groupIndex, group.filter((_, position) => position !== index)); }}><Icon name="close" /></button>
            </div>)}
            {group.length < LIMITS.conditions && <button type="button" className="ui-button"
              onClick={() => changeGroup(groupIndex, [...group, newCondition('time', sources)])}>E também…</button>}
          </fieldset>)}
          {conditions.length < LIMITS.groups && <button type="button" className="ui-button"
            onClick={() => change({ conditions: [...conditions, [newCondition('time', sources)]] })}>
            {conditions.length ? 'Ou então…' : 'Acrescentar condição'}</button>}
        </Node>
        {steps.map(({ key, step }, index) => {
          const own = step.task.type === 'wait' || step.task.type === 'confirm';
          return <Node key={key} id={'step-' + key} kind={`Ação ${index + 1}`} text={describeTask(step.task, sources)}
            problem={taskProblem(step.task, trigger)} open={open === 'step-' + key} onToggle={() => toggle('step-' + key)}
            actions={<span className="flow-actions">
              <button type="button" className="icon-button flow-up" disabled={!index} aria-label={`Subir ação ${index + 1}`}
                onClick={() => moveStep(index, index - 1)}><Icon name="chevron" /></button>
              <button type="button" className="icon-button" disabled={index === steps.length - 1} aria-label={`Descer ação ${index + 1}`}
                onClick={() => moveStep(index, index + 1)}><Icon name="chevron" /></button>
              <button type="button" className="icon-button ui-button-danger" aria-label={`Remover ação ${index + 1}`}
                onClick={() => removeStep(index)}><Icon name="close" /></button>
            </span>}>
            <div className="flow-fields">
              <TaskFields task={step.task} trigger={trigger} sources={sources} refresh={refresh} onChange={task => changeStep(key, { task })} />
            </div>
            {!own && <details className="step-limits">
              <summary>Prazo e falhas</summary>
              <div className="flow-fields">
                <NumberField label="Prazo em segundos" min={5} max={600} value={step.timeout} onChange={timeout => changeStep(key, { timeout })} />
                <label>Se falhar, tentar de novo
                  <select value={step.retries} onChange={event => changeStep(key, { retries: Number(event.target.value) })}>
                    <option value={0}>Não</option><option value={1}>1 vez</option><option value={2}>2 vezes</option><option value={3}>3 vezes</option>
                  </select></label>
                <label>Se ainda assim falhar
                  <select value={step.onError} onChange={event => changeStep(key, { onError: event.target.value as Step['onError'] })}>
                    <option value="stop">Parar a automação</option><option value="continue">Seguir para a próxima ação</option>
                  </select></label>
              </div>
            </details>}
          </Node>;
        })}
      </ol>
      {steps.length < LIMITS.steps && <div className="inline-input add-step">
        <label>Próxima ação
          <select value={adding} onChange={event => setAdding(event.target.value as Task['type'])}>
            {(Object.entries(taskLabels) as [Task['type'], string][]).map(([type, label]) =>
              <option key={type} value={type} disabled={type === 'shutdown' && !canShutDown}>
                {label}{type === 'shutdown' && !canShutDown ? ' (só no Windows)' : ''}</option>)}
          </select></label>
        <button type="button" className="ui-button" onClick={addStep}><Icon name="add" /> Acrescentar</button>
      </div>}
      <p className="sensitive-sr-only" role="status">{announced}</p>
      {test && <TestResult draft={test.draft} preview={test.preview} sources={sources} />}
      {error && <p className="control-feedback" role="alert"><PrivateText value={error} /></p>}
      <div className="device-actions">
        {trigger.type === 'manual' ? <button type="submit" className="ui-button ui-button-primary" disabled={busy}>Salvar</button> : <>
          <button type="submit" className="ui-button ui-button-primary" disabled={busy}>Salvar e ativar</button>
          <button type="button" className="ui-button" disabled={busy} onClick={() => save(false)}>Salvar desativada</button>
        </>}
        <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async value => {
          // O nome ainda pode estar vazio: ele não muda o teste.
          setTest({ draft: value, preview: await automationsApi.preview({ ...value, name: value.name || 'Teste' }) });
        })}>Testar sem executar</button>
        <button type="button" className="ui-button" disabled={busy} onClick={onCancel}>Cancelar</button>
      </div>
    </form>
  </section>;
}
