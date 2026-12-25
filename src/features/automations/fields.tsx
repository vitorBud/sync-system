import { useState, type ReactNode } from 'react';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { macTitlebar } from '../../platform/window';
import { connectApi, connectError, type SharedHit } from '../connect/api';
import { automationError, automationsApi } from './api';
import {
  clockText, conditionLabels, dayNames, EVERY_DAY, fileName, newCondition, newTrigger, parseClock, triggerLabels,
  type Condition, type Option, type Sources, type Task, type Trigger,
} from './rules';

/** Lista de nomes. O identificador nunca vai para a página, só a posição na lista. */
export function Choice({ label, options, value, empty, onChange }: {
  label: string; options: Option[]; value: string; empty: string; onChange: (id: string) => void;
}) {
  const index = options.findIndex(option => option.id === value);
  return <label>{label}
    <select value={index < 0 ? '' : String(index)} onChange={event => onChange(options[Number(event.target.value)]?.id ?? '')}>
      {index < 0 && <option value="" disabled>{value ? 'Não está mais disponível' : options.length ? 'Escolha…' : empty}</option>}
      {options.map((option, position) => <option key={position} value={position}>{maskedText(option.label)}</option>)}
    </select>
  </label>;
}

function Either({ label, value, yes, no, onChange }: {
  label: string; value: boolean; yes: string; no: string; onChange: (value: boolean) => void;
}) {
  return <label>{label}
    <select value={value ? 'yes' : 'no'} onChange={event => onChange(event.target.value === 'yes')}>
      <option value="yes">{yes}</option><option value="no">{no}</option>
    </select>
  </label>;
}

export function NumberField({ label, value, min, max, onChange }: {
  label: string; value: number; min: number; max: number; onChange: (value: number) => void;
}) {
  return <label>{label}
    <input type="number" inputMode="numeric" min={min} max={max} step={1} value={value || ''}
      onChange={event => onChange(Math.min(9999, Math.max(0, Math.round(Number(event.target.value)) || 0)))} />
  </label>;
}

function Clock({ label, value, onChange }: { label: string; value: number; onChange: (minutes: number) => void }) {
  return <label>{label}
    <input type="time" required value={clockText(value)} onChange={event => {
      const minutes = parseClock(event.target.value);
      if (minutes !== undefined) onChange(minutes);
    }} />
  </label>;
}

function Days({ days, onChange }: { days: number[]; onChange: (days: number[]) => void }) {
  return <fieldset className="day-picker">
    <legend>Dias</legend>
    {EVERY_DAY.map(day => <button key={day} type="button" className="ui-button" aria-pressed={days.includes(day)} aria-label={dayNames[day]}
      onClick={() => onChange(days.includes(day) ? days.filter(item => item !== day) : [...days, day].sort())}>
      {dayNames[day].slice(0, 3)}</button>)}
  </fieldset>;
}

function Program({ process, sources, onChange }: { process: string; sources: Sources; onChange: (process: string) => void }) {
  const games = sources.games.flatMap(game => game.process ? [{ id: game.process, label: game.label }] : []);
  return <>
    {games.length > 0 && <Choice label="Jogo da Biblioteca" options={games} value={games.some(game => game.id === process) ? process : ''}
      empty="" onChange={onChange} />}
    <label>Nome do programa
      <input value={process} spellCheck={false} autoCapitalize="none" autoCorrect="off" placeholder={macTitlebar ? 'Safari' : 'eldenring.exe'}
        onChange={event => onChange(event.target.value)} />
      <small>Como aparece no {macTitlebar ? 'Monitor de Atividade' : 'Gerenciador de Tarefas'}, sem o caminho.</small>
    </label>
  </>;
}

/** Guarda a rede em uso agora com um nome. O roteador que a identifica fica no backend. */
export function AddNetwork({ onAdded }: { onAdded: () => void }) {
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string }>();
  async function add() {
    setBusy(true);
    setResult(undefined);
    try {
      await automationsApi.addNetwork(name);
      setResult({ ok: true, text: 'Rede guardada.' });
      setName('');
      onAdded();
    } catch (cause) { setResult({ ok: false, text: automationError(cause) }); }
    finally { setBusy(false); }
  }
  return <div className="add-network">
    <label>Guardar a rede em uso agora
      <input value={name} maxLength={60} placeholder="Casa" onChange={event => setName(event.target.value)}
        onKeyDown={event => { if (event.key === 'Enter') { event.preventDefault(); if (name.trim() && !busy) void add(); } }} />
    </label>
    <button type="button" className="ui-button" disabled={busy || !name.trim()} onClick={() => void add()}>{busy ? 'Guardando…' : 'Guardar rede'}</button>
    {result && <p role={result.ok ? 'status' : 'alert'}>{result.text}</p>}
  </div>;
}

function Place({ network, connected, yes, no, sources, onChange, refresh }: {
  network: string; connected: boolean; yes: string; no: string; sources: Sources;
  onChange: (value: { network: string; connected: boolean }) => void; refresh: () => void;
}) {
  return <>
    <Choice label="Rede" options={sources.networks} value={network} empty="Nenhuma rede guardada" onChange={id => onChange({ network: id, connected })} />
    <Either label="Situação" value={connected} yes={yes} no={no} onChange={value => onChange({ network, connected: value })} />
    <AddNetwork onAdded={refresh} />
  </>;
}

export function TriggerFields({ trigger, sources, onChange, refresh }: {
  trigger: Trigger; sources: Sources; onChange: (trigger: Trigger) => void; refresh: () => void;
}) {
  return <>
    <label>Quando
      <select value={trigger.type} onChange={event => onChange(newTrigger(event.target.value as Trigger['type'], sources))}>
        {Object.entries(triggerLabels).map(([type, label]) => <option key={type} value={type}>{label}</option>)}
      </select>
    </label>
    {trigger.type === 'schedule' && <>
      <Clock label="Horário" value={trigger.hour * 60 + trigger.minute}
        onChange={minutes => onChange({ ...trigger, hour: Math.floor(minutes / 60), minute: minutes % 60 })} />
      <Days days={trigger.days} onChange={days => onChange({ ...trigger, days })} />
      <small>Se o SYNC estiver fechado ou o computador suspenso nesse horário, a regra espera o próximo.</small>
    </>}
    {trigger.type === 'program' && <>
      <Program process={trigger.process} sources={sources} onChange={process => onChange({ ...trigger, process })} />
      <Either label="Momento" value={trigger.opened} yes="Quando abrir" no="Quando fechar" onChange={opened => onChange({ ...trigger, opened })} />
    </>}
    {trigger.type === 'device' && <>
      <Choice label="Computador" options={sources.devices} value={trigger.device} empty="Nenhum computador pareado"
        onChange={device => onChange({ ...trigger, device })} />
      <Either label="Momento" value={trigger.reachable} yes="Quando responder ao SYNC" no="Quando parar de responder"
        onChange={reachable => onChange({ ...trigger, reachable })} />
      {!trigger.reachable && <small>Parar de responder pode ser rede, suspensão ou desligamento. O SYNC não sabe qual deles.</small>}
    </>}
    {trigger.type === 'network' && <Place network={trigger.network} connected={trigger.connected} yes="Ao entrar" no="Ao sair"
      sources={sources} refresh={refresh} onChange={value => onChange({ type: 'network', ...value })} />}
    {trigger.type === 'fileAdded' && <>
      <Choice label="Pasta" options={sources.folders} value={trigger.folder} empty="Nenhuma pasta com busca autorizada"
        onChange={folder => onChange({ ...trigger, folder })} />
      <small>Só pastas com busca autorizada em Memória aparecem aqui.</small>
    </>}
    {trigger.type === 'transferCompleted' && <label>Sentido
      <select value={trigger.incoming === null ? 'any' : trigger.incoming ? 'in' : 'out'}
        onChange={event => onChange({ ...trigger, incoming: event.target.value === 'any' ? null : event.target.value === 'in' })}>
        <option value="in">Recebimento</option><option value="out">Envio</option><option value="any">Qualquer um</option>
      </select>
    </label>}
  </>;
}

export function ConditionFields({ condition, sources, onChange, refresh }: {
  condition: Condition; sources: Sources; onChange: (condition: Condition) => void; refresh: () => void;
}) {
  return <>
    <label>Condição
      <select value={condition.type} onChange={event => onChange(newCondition(event.target.value as Condition['type'], sources))}>
        {Object.entries(conditionLabels).map(([type, label]) => <option key={type} value={type}>{label}</option>)}
      </select>
    </label>
    {condition.type === 'time' && <>
      <Clock label="Início" value={condition.from} onChange={from => onChange({ ...condition, from })} />
      <Clock label="Fim" value={condition.to} onChange={to => onChange({ ...condition, to })} />
      <Days days={condition.days} onChange={days => onChange({ ...condition, days })} />
      {condition.to < condition.from && <small>O intervalo passa da meia-noite e conta como o dia em que começou.</small>}
    </>}
    {condition.type === 'device' && <>
      <Choice label="Computador" options={sources.devices} value={condition.device} empty="Nenhum computador pareado"
        onChange={device => onChange({ ...condition, device })} />
      <Either label="Situação" value={condition.reachable} yes="Respondendo ao SYNC" no="Sem responder"
        onChange={reachable => onChange({ ...condition, reachable })} />
    </>}
    {condition.type === 'network' && <Place network={condition.network} connected={condition.connected} yes="Nesta rede" no="Fora desta rede"
      sources={sources} refresh={refresh} onChange={value => onChange({ type: 'network', ...value })} />}
    {condition.type === 'power' && <Either label="Energia" value={condition.plugged} yes="Ligado na tomada" no="Usando a bateria"
      onChange={plugged => onChange({ ...condition, plugged })} />}
    {condition.type === 'program' && <>
      <Program process={condition.process} sources={sources} onChange={process => onChange({ ...condition, process })} />
      <Either label="Situação" value={condition.running} yes="Aberto" no="Fechado" onChange={running => onChange({ ...condition, running })} />
    </>}
  </>;
}

function SharedFile({ task, onChange }: { task: Extract<Task, { type: 'requestFile' }>; onChange: (task: Task) => void }) {
  const [term, setTerm] = useState('');
  const [hits, setHits] = useState<SharedHit[]>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function search() {
    setBusy(true);
    setError('');
    try { setHits((await connectApi.search({ term: term.trim(), fingerprint: task.device, category: 'files', offset: 0 })).hits); }
    catch (cause) { setError(connectError(cause)); }
    finally { setBusy(false); }
  }
  return <div className="file-choice">
    {task.title && <p>Escolhido: <PrivateText value={task.title} /></p>}
    <div className="inline-input">
      <label>Procurar nos arquivos que ele compartilha
        <input value={term} disabled={!task.device} onChange={event => setTerm(event.target.value)}
          onKeyDown={event => { if (event.key === 'Enter') { event.preventDefault(); if (task.device && !busy) void search(); } }} /></label>
      <button type="button" className="ui-button" disabled={busy || !task.device} onClick={() => void search()}>{busy ? 'Procurando…' : 'Procurar'}</button>
    </div>
    {error && <p role="alert">{error}</p>}
    {hits && <ul role="list" aria-label="Arquivos encontrados">
      {hits.slice(0, 8).map(hit => <li key={hit.item.id}><button type="button" className="ui-button" aria-pressed={hit.item.id === task.entity}
        onClick={() => onChange({ ...task, entity: hit.item.id, title: hit.item.title })}>{maskedText(hit.item.title)}</button></li>)}
      {!hits.length && <li role="status">Nenhum arquivo compartilhado com esse nome.</li>}
    </ul>}
    <small>O pedido precisa ser aceito no outro computador, e você escolhe a pasta quando o arquivo chegar.</small>
  </div>;
}

export function TaskFields({ task, trigger, sources, onChange, refresh }: {
  task: Task; trigger: Trigger; sources: Sources; onChange: (task: Task) => void; refresh: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function pick(choose: () => Promise<void>) {
    setBusy(true);
    setError('');
    try { await choose(); }
    catch (cause) { setError(automationError(cause)); }
    finally { setBusy(false); }
  }
  const device = (label: string, value: string, change: (id: string) => void) =>
    <Choice label={label} options={sources.devices} value={value} empty="Nenhum computador pareado" onChange={change} />;
  const fields = (): ReactNode => {
    switch (task.type) {
      case 'wake': return <small>Usa o destino de Wake-on-LAN salvo em Dispositivos. O SYNC confirma o envio, não que o computador ligou.</small>;
      case 'wakeThrough': return <>
        {device('Quem envia o despertar', task.relay, relay => onChange({ ...task, relay }))}
        {device('Quem será despertado', task.target, target => onChange({ ...task, target }))}
        <small>O computador que envia precisa ter o SYNC Bridge ativo e autorizar o pedido.</small>
      </>;
      case 'openApplication': return <>
        <Choice label="Aplicativo" options={sources.applications} value={task.application} empty="Nenhum aplicativo escolhido"
          onChange={application => onChange({ ...task, application })} />
        <button type="button" className="ui-button" disabled={busy} onClick={() => void pick(async () => {
          const application = await automationsApi.pickApplication();
          if (application) { onChange({ ...task, application }); refresh(); }
        })}>Escolher outro aplicativo…</button>
      </>;
      case 'launchGame': return <Choice label="Jogo" options={sources.games} value={task.game} empty="Nenhum jogo na Biblioteca"
        onChange={game => onChange({ ...task, game })} />;
      case 'openProject': return <>
        <Choice label="Projeto" options={sources.projects} value={task.project} empty="Nenhum projeto autorizado"
          onChange={project => onChange({ ...task, project })} />
        <Either label="Abrir" value={task.editor} yes="No editor do projeto" no="A pasta" onChange={editor => onChange({ ...task, editor })} />
      </>;
      case 'notify': return <label>Texto do aviso
        <input value={task.text} maxLength={200} onChange={event => onChange({ ...task, text: event.target.value })} />
        <small>O aviso do sistema pode aparecer com a tela bloqueada.</small></label>;
      case 'sendFile': return <>
        {device('Para', task.device, id => onChange({ ...task, device: id }))}
        {trigger.type === 'fileAdded' && <Either label="Arquivo" value={!task.file} yes="O arquivo novo que disparou a regra" no="Um arquivo escolhido agora"
          onChange={added => {
            if (added) onChange({ ...task, file: null });
            else void pick(async () => {
              const chosen = await automationsApi.pickFile();
              if (chosen) onChange({ ...task, file: chosen.file });
            });
          }} />}
        {task.file && <p>Escolhido: <PrivateText value={fileName(task.file.path)} /></p>}
        {(trigger.type !== 'fileAdded' || task.file) && <button type="button" className="ui-button" disabled={busy} onClick={() => void pick(async () => {
          const chosen = await automationsApi.pickFile();
          if (chosen) onChange({ ...task, file: chosen.file });
        })}>{task.file ? 'Trocar arquivo…' : 'Escolher arquivo…'}</button>}
        <small>O arquivo precisa estar numa pasta com busca autorizada, e o outro computador aceita o recebimento.</small>
      </>;
      case 'requestFile': return <>
        {device('De', task.device, id => onChange({ ...task, device: id, entity: '', title: '' }))}
        <SharedFile key={task.device} task={task} onChange={onChange} />
      </>;
      case 'dailySummary': return <small>Mostra só totais, como tempo de uso e quantidade de arquivos, num aviso do sistema. Precisa da Memória ativa.</small>;
      case 'suspend': return <small>Trabalhos abertos continuam na memória do computador, mas transferências em andamento param.</small>;
      case 'shutdown': return <small>Desliga o Windows sem perguntar de novo. Acrescente antes Pedir confirmação se quiser poder recusar.</small>;
      case 'wait': return <NumberField label="Segundos" min={1} max={3600} value={task.seconds} onChange={seconds => onChange({ ...task, seconds })} />;
      case 'confirm': return <>
        <label>Pergunta
          <input value={task.text} maxLength={200} onChange={event => onChange({ ...task, text: event.target.value })} /></label>
        <NumberField label="Segundos para responder" min={15} max={3600} value={task.seconds} onChange={seconds => onChange({ ...task, seconds })} />
        <small>Sem resposta até o fim do prazo, a regra para aqui.</small>
      </>;
    }
  };
  return <>{fields()}{error && <p role="alert">{error}</p>}</>;
}
