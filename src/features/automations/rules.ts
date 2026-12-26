// O que uma regra é e como ela aparece em palavras. Sem React, para teste direto no Node.
// Os limites e a autorização são conferidos no backend; aqui só se aponta o que falta preencher.
import { and } from '../../i18n/language.ts';

export type FileRef = { folder: string; path: string };
export type Trigger =
  | { type: 'manual' }
  | { type: 'startup' }
  | { type: 'schedule'; hour: number; minute: number; days: number[] }
  | { type: 'program'; process: string; opened: boolean }
  | { type: 'device'; device: string; reachable: boolean }
  | { type: 'network'; network: string; connected: boolean }
  | { type: 'fileAdded'; folder: string }
  | { type: 'transferCompleted'; incoming: boolean | null };
export type Condition =
  | { type: 'time'; from: number; to: number; days: number[] }
  | { type: 'device'; device: string; reachable: boolean }
  | { type: 'network'; network: string; connected: boolean }
  | { type: 'power'; plugged: boolean }
  | { type: 'program'; process: string; running: boolean };
export type Task =
  | { type: 'wake' }
  | { type: 'wakeThrough'; relay: string; target: string }
  | { type: 'openApplication'; application: string }
  | { type: 'launchGame'; game: string }
  | { type: 'openProject'; project: string; editor: boolean }
  | { type: 'notify'; text: string }
  /** Sem arquivo, vale o que disparou a regra. */
  | { type: 'sendFile'; device: string; file: FileRef | null }
  | { type: 'requestFile'; device: string; entity: string; title: string }
  | { type: 'dailySummary' }
  | { type: 'suspend' }
  | { type: 'shutdown' }
  | { type: 'wait'; seconds: number }
  | { type: 'confirm'; text: string; seconds: number };
export type Step = { task: Task; timeout: number; retries: number; onError: 'stop' | 'continue' };
export type Draft = {
  id: string | null; name: string; trigger: Trigger;
  /** Grupos ligados por OU. Dentro de um grupo, todas precisam valer. */
  conditions: Condition[][];
  steps: Step[]; perHour: number;
};
export type Rule = Draft & { id: string };

export type Option = { id: string; label: string };
/** Nomes do que uma regra pode usar neste computador. */
export type Sources = {
  devices: Option[]; networks: Option[]; applications: Option[]; projects: Option[]; folders: Option[];
  games: (Option & { process: string | null })[];
};
export const noSources: Sources = { devices: [], networks: [], applications: [], projects: [], folders: [], games: [] };

export const LIMITS = { steps: 20, groups: 4, conditions: 6 };
export const EVERY_DAY = [0, 1, 2, 3, 4, 5, 6];
export const WEEKDAYS = [1, 2, 3, 4, 5];
export const dayNames = ['domingo', 'segunda', 'terça', 'quarta', 'quinta', 'sexta', 'sábado'];

export const triggerLabels: Record<Trigger['type'], string> = {
  manual: 'Quando eu pedir',
  schedule: 'Num horário',
  startup: 'Quando o SYNC iniciar',
  program: 'Quando um aplicativo ou jogo abrir ou fechar',
  device: 'Quando um computador responder ou parar de responder',
  network: 'Quando entrar numa rede ou sair dela',
  fileAdded: 'Quando surgir um arquivo numa pasta',
  transferCompleted: 'Quando uma transferência terminar',
};
export const conditionLabels: Record<Condition['type'], string> = {
  time: 'Horário e dias',
  device: 'Computador respondendo',
  network: 'Rede em uso',
  power: 'Ligado na tomada',
  program: 'Aplicativo ou jogo aberto',
};
export const taskLabels: Record<Task['type'], string> = {
  notify: 'Mostrar um aviso',
  confirm: 'Pedir confirmação',
  wait: 'Esperar',
  openApplication: 'Abrir um aplicativo',
  launchGame: 'Abrir um jogo',
  openProject: 'Abrir um projeto',
  wake: 'Despertar o PC configurado',
  wakeThrough: 'Despertar por outro computador',
  sendFile: 'Enviar um arquivo',
  requestFile: 'Pedir um arquivo',
  dailySummary: 'Mostrar o resumo do dia',
  suspend: 'Suspender este computador',
  shutdown: 'Desligar este computador',
};

export const runStates: Record<string, string> = {
  running: 'Em execução',
  completed: 'Terminou',
  partial: 'Terminou com falhas',
  failed: 'Parou numa falha',
  cancelled: 'Cancelada',
  declined: 'Você não confirmou',
  unanswered: 'Sem resposta a tempo',
  loop: 'Interrompida: a regra disparava a si mesma',
  limited: 'Não rodou: limite por hora',
  unauthorized: 'Não rodou: falta autorização',
  interrupted: 'O SYNC fechou durante a execução',
};
/** "Solicitada" quer dizer que o pedido saiu, sem confirmação do efeito. */
export const stepStates: Record<string, string> = {
  completed: 'Concluída',
  requested: 'Solicitada',
  failed: 'Falhou',
  timedOut: 'Passou do prazo',
  cancelled: 'Cancelada',
  declined: 'Não confirmada',
  unanswered: 'Sem resposta',
  skipped: 'Não rodou',
  interrupted: 'Interrompida',
};
const good = new Set(['completed', 'requested', 'running']);
export const tone = (state: string) => good.has(state) ? 'good' : ['failed', 'timedOut', 'loop', 'unauthorized'].includes(state) ? 'bad' : 'neutral';

export function newTrigger(type: Trigger['type'], sources: Sources): Trigger {
  switch (type) {
    case 'schedule': return { type, hour: 18, minute: 0, days: [...EVERY_DAY] };
    case 'program': return { type, process: '', opened: true };
    case 'device': return { type, device: only(sources.devices), reachable: true };
    case 'network': return { type, network: only(sources.networks), connected: true };
    case 'fileAdded': return { type, folder: only(sources.folders) };
    case 'transferCompleted': return { type, incoming: true };
    default: return { type };
  }
}

export function newCondition(type: Condition['type'], sources: Sources): Condition {
  switch (type) {
    case 'time': return { type, from: 8 * 60, to: 22 * 60, days: [...EVERY_DAY] };
    case 'device': return { type, device: only(sources.devices), reachable: true };
    case 'network': return { type, network: only(sources.networks), connected: true };
    case 'power': return { type, plugged: true };
    case 'program': return { type, process: '', running: true };
  }
}

export function newTask(type: Task['type'], sources: Sources): Task {
  switch (type) {
    case 'wakeThrough': return { type, relay: '', target: '' };
    case 'openApplication': return { type, application: only(sources.applications) };
    case 'launchGame': return { type, game: only(sources.games) };
    case 'openProject': return { type, project: only(sources.projects), editor: false };
    case 'notify': return { type, text: '' };
    case 'sendFile': return { type, device: only(sources.devices), file: null };
    case 'requestFile': return { type, device: only(sources.devices), entity: '', title: '' };
    case 'wait': return { type, seconds: 10 };
    case 'confirm': return { type, text: '', seconds: 120 };
    default: return { type };
  }
}

export const newStep = (task: Task): Step => ({ task, timeout: 60, retries: 0, onError: 'stop' });

export const emptyDraft = (): Draft => ({ id: null, name: '', trigger: { type: 'manual' }, conditions: [], steps: [], perHour: 12 });

export const draftOf = ({ id, name, trigger, conditions, steps, perHour }: Rule): Draft =>
  ({ id, name, trigger, conditions, steps, perHour });

/** Preenche sozinho só quando existe uma única opção. */
const only = (options: Option[]) => options.length === 1 ? options[0].id : '';

const nameOf = (options: Option[], id: string, missing: string) => options.find(option => option.id === id)?.label ?? missing;
const two = (value: number) => String(value).padStart(2, '0');
export const clockText = (minutes: number) => `${two(Math.floor(minutes / 60))}:${two(minutes % 60)}`;
export const parseClock = (text: string) => {
  const match = /^(\d{1,2}):(\d{2})/.exec(text);
  return match && +match[1] < 24 && +match[2] < 60 ? +match[1] * 60 + +match[2] : undefined;
};

export function describeDays(days: number[]) {
  const chosen = [...new Set(days)].sort();
  if (chosen.length === 7) return 'todo dia';
  if (chosen.join() === WEEKDAYS.join()) return 'de segunda a sexta';
  if (chosen.join() === '0,6') return 'sábado e domingo';
  return chosen.map(day => dayNames[day]).join(', ') || 'nenhum dia';
}

export function describeSeconds(seconds: number) {
  if (seconds < 60) return `${seconds} s`;
  const rest = seconds % 60;
  return seconds >= 3600 && !rest && seconds % 3600 === 0 ? `${seconds / 3600} h`
    : `${Math.floor(seconds / 60)} min${rest ? ` ${rest} s` : ''}`;
}

const device = (sources: Sources, id: string) => nameOf(sources.devices, id, id ? 'computador não pareado' : 'computador a escolher');
const network = (sources: Sources, id: string) => nameOf(sources.networks, id, id ? 'rede excluída' : 'rede a escolher');

export function describeTrigger(trigger: Trigger, sources: Sources): string {
  switch (trigger.type) {
    case 'manual': return 'Quando você pedir';
    case 'startup': return 'Quando o SYNC iniciar';
    case 'schedule': return `Às ${two(trigger.hour)}:${two(trigger.minute)}, ${describeDays(trigger.days)}`;
    case 'program': return `Quando ${trigger.process || 'o programa a escolher'} ${trigger.opened ? 'abrir' : 'fechar'}`;
    case 'device': return `Quando ${device(sources, trigger.device)} ${trigger.reachable ? 'responder' : 'parar de responder'}`;
    case 'network': return `Ao ${trigger.connected ? 'entrar em' : 'sair de'}: ${network(sources, trigger.network)}`;
    case 'fileAdded': return `Quando surgir um arquivo em: ${nameOf(sources.folders, trigger.folder, trigger.folder ? 'pasta sem busca autorizada' : 'pasta a escolher')}`;
    case 'transferCompleted': return trigger.incoming === null ? 'Quando uma transferência terminar'
      : trigger.incoming ? 'Quando um recebimento terminar' : 'Quando um envio terminar';
  }
}

export function describeCondition(condition: Condition, sources: Sources): string {
  switch (condition.type) {
    case 'time': return `Entre ${clockText(condition.from)} e ${clockText(condition.to)}, ${describeDays(condition.days)}`;
    case 'device': return `${device(sources, condition.device)} ${condition.reachable ? 'respondendo' : 'sem responder'}`;
    case 'network': return `${condition.connected ? 'Na rede' : 'Fora da rede'}: ${network(sources, condition.network)}`;
    case 'power': return condition.plugged ? 'Ligado na tomada' : 'Usando a bateria';
    case 'program': return `${condition.process || 'Programa a escolher'} ${condition.running ? 'aberto' : 'fechado'}`;
  }
}

export function describeConditions(groups: Condition[][], sources: Sources) {
  const words = groups.map((group, groupIndex) => group.map((item, index) => {
    const text = describeCondition(item, sources);
    // No meio da frase vai em minúscula, menos quando começa por um nome.
    const named = item.type === 'device' || item.type === 'program';
    return named || (!groupIndex && !index) ? text : text[0].toLowerCase() + text.slice(1);
  }).join(and()));
  return words.length ? words.reduce((all, next) => `${all}, ou ${next}`) : '';
}

export const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? path;

export function describeTask(task: Task, sources: Sources): string {
  switch (task.type) {
    case 'wakeThrough': return `Pedir a ${device(sources, task.relay)} que desperte ${device(sources, task.target)}`;
    case 'openApplication': return `Abrir ${nameOf(sources.applications, task.application, 'aplicativo a escolher')}`;
    case 'launchGame': return `Abrir ${nameOf(sources.games, task.game, task.game ? 'um jogo que saiu da Biblioteca' : 'jogo a escolher')}`;
    case 'openProject': return `Abrir ${nameOf(sources.projects, task.project, task.project ? 'um projeto indisponível' : 'projeto a escolher')}${task.editor ? ' no editor' : ''}`;
    case 'notify': return `Avisar: ${task.text || 'texto a escrever'}`;
    case 'sendFile': return `Enviar ${task.file ? fileName(task.file.path) : 'o arquivo novo'} para ${device(sources, task.device)}`;
    case 'requestFile': return `Pedir ${task.title || 'arquivo a escolher'} a ${device(sources, task.device)}`;
    case 'wait': return `Esperar ${describeSeconds(task.seconds)}`;
    case 'confirm': return `Perguntar: ${task.text || 'texto a escrever'}`;
    default: return taskLabels[task.type];
  }
}

const programProblem = (process: string) => !process.trim() ? 'Informe o nome do programa.'
  : /[\\/]/.test(process) ? 'Informe só o nome do programa, sem o caminho.' : undefined;

/** O que ainda falta escolher. O backend confere de novo ao guardar. */
export function triggerProblem(trigger: Trigger): string | undefined {
  switch (trigger.type) {
    case 'schedule': return trigger.days.length ? undefined : 'Escolha ao menos um dia.';
    case 'program': return programProblem(trigger.process);
    case 'device': return trigger.device ? undefined : 'Escolha um computador pareado.';
    case 'network': return trigger.network ? undefined : 'Escolha uma rede conhecida.';
    case 'fileAdded': return trigger.folder ? undefined : 'Escolha uma pasta com busca autorizada.';
    default: return undefined;
  }
}

export function conditionProblem(condition: Condition): string | undefined {
  switch (condition.type) {
    case 'time': return condition.from === condition.to ? 'O início e o fim precisam ser diferentes.'
      : condition.days.length ? undefined : 'Escolha ao menos um dia.';
    case 'power': return undefined;
    case 'program': return programProblem(condition.process);
    default: return triggerProblem(condition);
  }
}

export function taskProblem(task: Task, trigger: Trigger): string | undefined {
  switch (task.type) {
    case 'wakeThrough': return !task.relay || !task.target ? 'Escolha os dois computadores.'
      : task.relay === task.target ? 'Escolha dois computadores diferentes.' : undefined;
    case 'openApplication': return task.application ? undefined : 'Escolha um aplicativo.';
    case 'launchGame': return task.game ? undefined : 'Escolha um jogo.';
    case 'openProject': return task.project ? undefined : 'Escolha um projeto.';
    case 'notify': case 'confirm': return task.text.trim() ? undefined : 'Escreva o texto.';
    case 'sendFile': return !task.device ? 'Escolha um computador pareado.'
      : task.file || trigger.type === 'fileAdded' ? undefined : 'Escolha o arquivo.';
    case 'requestFile': return !task.device ? 'Escolha um computador pareado.' : task.entity ? undefined : 'Escolha o arquivo.';
    default: return undefined;
  }
}

/** Troca um passo de lugar. Fora da lista, nada muda. */
export function moved<T>(items: T[], from: number, to: number): T[] {
  if (to < 0 || to >= items.length || from === to) return items;
  const next = [...items];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

export type Template = { id: string; title: string; detail: string; build: (sources: Sources) => Draft };

const template = (name: string, trigger: Trigger, tasks: Task[]): Draft =>
  ({ ...emptyDraft(), name, trigger, steps: tasks.map(newStep) });

export const templates: Template[] = [
  {
    id: 'home', title: 'Ligar o PC ao chegar em casa',
    detail: 'Quando este computador entra na rede de casa, desperta o PC configurado.',
    build: sources => template('Ligar o PC ao chegar em casa', newTrigger('network', sources), [{ type: 'wake' }]),
  },
  {
    id: 'game', title: 'Preparar o ambiente ao abrir um jogo',
    detail: 'Quando o jogo abre, abre também um aplicativo, como o de voz.',
    build: sources => template('Preparar o ambiente para jogar',
      { type: 'program', process: '', opened: true }, [newTask('openApplication', sources)]),
  },
  {
    id: 'day', title: 'Resumo dos projetos no fim do dia',
    detail: 'De segunda a sexta às 18:00, mostra um aviso com os totais do dia. Usa a Memória deste computador.',
    build: () => template('Resumo do dia', { type: 'schedule', hour: 18, minute: 0, days: [...WEEKDAYS] }, [{ type: 'dailySummary' }]),
  },
  {
    id: 'download', title: 'Sugerir o envio de um download',
    detail: 'Quando surge um arquivo na pasta, pergunta antes de enviar ao outro computador.',
    build: sources => template('Enviar downloads', newTrigger('fileAdded', sources), [
      { type: 'confirm', text: 'Enviar este arquivo ao outro computador?', seconds: 600 },
      newTask('sendFile', sources),
    ]),
  },
];
