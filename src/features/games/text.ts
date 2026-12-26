import { formatSize } from '../connect/transferText.ts';
import { formatDateTime, formatTime } from '../memory/time.ts';
import type { Activity, GameSource, Shelf, SteamGame, Title, Trip } from './api.ts';

export const sourceNames: Record<GameSource, string> = {
  steam: 'Steam', epic: 'Epic Games', xbox: 'Xbox', gog: 'GOG', ubisoft: 'Ubisoft Connect', ea: 'EA App', battle_net: 'Battle.net',
  application: 'Aplicativo', folder: 'Pasta', manual: 'Cadastrado', other: 'Outra plataforma',
};
export const sourceOrder = Object.keys(sourceNames) as GameSource[];

export const count = (value: number, one: string, many: string) => value === 1 ? `1 ${one}` : `${value.toLocaleString('pt-BR')} ${many}`;
export const gamesText = (value: number) => count(value, 'jogo', 'jogos');

export function durationText(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  if (!minutes) return seconds > 0 ? 'menos de 1 min' : '0 min';
  const hours = Math.floor(minutes / 60);
  return [hours && `${hours.toLocaleString('pt-BR')} h`, minutes % 60 && `${minutes % 60} min`].filter(Boolean).join(' ');
}

const evidence: Record<Activity['from'], string> = {
  steam: 'segundo a Steam', measured: 'medido pelo SYNC', opened: 'aberto pelo SYNC',
};
export const activityText = ({ atUtcMs, from }: Activity) => `${formatDateTime(atUtcMs)}, ${evidence[from]}`;

/** Um jogo sem consulta não aparece como um jogo sem conquistas. */
export function achievementsText({ achieved, achievements }: SteamGame) {
  if (achievements === null) return 'Ainda não consultadas';
  if (!achievements) return 'Este jogo não tem';
  return `${achieved ?? 0} de ${achievements}`;
}

export const sourcesOf = (title: Title) => [...new Set([...title.copies, ...title.elsewhere].map(copy => copy.source))];

/** `place`: vazio para todos, `here` para este computador ou a chave de outro. */
export type Filter = { query: string; favorites: boolean; source: GameSource | ''; place: string; collection: string };
export const everything: Filter = { query: '', favorites: false, source: '', place: '', collection: '' };

const fold = (value: string) => value.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase('pt-BR');

export function matching(titles: readonly Title[], filter: Filter) {
  const words = fold(filter.query).split(/\s+/).filter(Boolean);
  return titles.filter(title => {
    if (filter.favorites && !title.favorite) return false;
    if (filter.collection && !title.collections.includes(filter.collection)) return false;
    // Plataforma e computador valem para a mesma cópia.
    const copies = [...title.copies.map(copy => ({ place: 'here', source: copy.source })),
      ...title.elsewhere.map(copy => ({ place: copy.fingerprint, source: copy.source }))];
    if (!copies.some(copy => (!filter.source || copy.source === filter.source) && (!filter.place || copy.place === filter.place))) return false;
    if (!words.length) return true;
    const text = fold([title.name, ...sourcesOf(title).map(source => sourceNames[source])].join(' '));
    return words.every(word => text.includes(word));
  });
}

export const orders = {
  name: 'Nome', activity: 'Última atividade', steam: 'Horas na Steam', measured: 'Tempo medido pelo SYNC', size: 'Espaço em disco',
} as const;
export type Order = keyof typeof orders;

const weigh: Record<Exclude<Order, 'name'>, (title: Title) => number> = {
  activity: title => title.lastActivity?.atUtcMs ?? -1,
  steam: title => title.steam?.minutes ?? -1,
  measured: title => title.measured?.seconds ?? -1,
  size: title => title.sizeBytes ?? -1,
};

/** Quem não tem o dado vai para o fim, na ordem do nome. */
export function ordered(titles: readonly Title[], order: Order) {
  if (order === 'name') return [...titles].sort((a, b) => Number(b.favorite) - Number(a.favorite));
  return [...titles].sort((a, b) => weigh[order](b) - weigh[order](a));
}

/** A linha do cartão acompanha a ordem escolhida e diz de onde veio o número. */
export function factText(title: Title, order: Order) {
  switch (order) {
    case 'steam': return title.steam ? `${durationText(title.steam.minutes * 60)} na Steam` : 'Sem horas da Steam';
    case 'measured': return title.measured ? `${durationText(title.measured.seconds)} medidos aqui` : 'Sem tempo medido';
    case 'size': return title.sizeBytes === null ? 'Espaço não informado' : formatSize(title.sizeBytes);
    default: return title.lastActivity ? `Última vez em ${formatDateTime(title.lastActivity.atUtcMs)}` : 'Sem atividade conhecida';
  }
}

/** Uma plataforma que falhou não aparece como uma plataforma sem jogos. */
export function shelfNotices(shelves: readonly Shelf[]) {
  return shelves.flatMap(({ source, failed, unread }) => {
    const name = source === 'folder' ? 'As pastas de jogos' : source === 'application' ? 'Os aplicativos de jogos' : source === 'manual' ? 'Os jogos cadastrados' : sourceNames[source];
    if (failed) return [`${name}: não foi possível ler agora. O resto da Biblioteca continua valendo.`];
    return unread ? [`${name}: ${count(unread, 'item não pôde', 'itens não puderam')} ser ${unread === 1 ? 'lido' : 'lidos'}.`] : [];
  });
}

export function steamRefreshedText(left: number) {
  return left ? `Horas atualizadas. Faltam as conquistas de ${gamesText(left)}: atualize de novo para continuar.` : 'Horas e conquistas atualizadas.';
}

export type Step = { id: 'answer' | 'wake' | 'wait' | 'open'; label: string; state: 'done' | 'sent' | 'now' | 'next' | 'failed' | 'skipped'; detail: string };
export const travelling = (trip: Trip) => trip.phase === 'checking' || trip.phase === 'waking' || trip.phase === 'waiting';

/** Cada fase só fica pronta com a própria evidência. Um despertar enviado não diz que o computador ligou. */
export function tripSteps(trip: Trip, computer: string): Step[] {
  const { phase } = trip;
  const woken = trip.wokenAtUtcMs !== null;
  const stopped = phase === 'cancelled';
  const answeredAwake = phase === 'ready' && !woken;
  const by = trip.via === 'bridge' ? 'pelo SYNC Bridge de outro computador seu' : 'por este computador';
  return [
    { id: 'answer', label: 'Ver se já responde',
      state: phase === 'checking' ? 'now' : answeredAwake ? 'done' : stopped && !woken ? 'skipped' : 'failed',
      detail: phase === 'checking' ? `Perguntando ao ${computer}…`
        : answeredAwake ? 'Respondeu. Não foi preciso despertar.'
          : stopped && !woken ? 'Você cancelou.' : 'Não respondeu ao primeiro pedido. Isso não quer dizer que está desligado.' },
    { id: 'wake', label: 'Despertar',
      state: phase === 'waking' ? 'now' : woken ? 'sent' : phase === 'unwakeable' ? 'failed' : phase === 'checking' ? 'next' : 'skipped',
      detail: phase === 'waking' ? 'Enviando o pedido…'
        : woken ? `Pedido enviado ${by} às ${formatTime(trip.wokenAtUtcMs!)}. O envio não confirma que ele ligou.`
          : phase === 'unwakeable' ? trip.message ?? 'Não foi possível enviar o pedido.'
            : answeredAwake ? 'Não foi preciso.' : '' },
    { id: 'wait', label: 'Confirmar a comunicação',
      state: phase === 'ready' ? 'done' : phase === 'waiting' ? 'now' : phase === 'silent' ? 'failed' : stopped || phase === 'unwakeable' ? 'skipped' : 'next',
      detail: phase === 'ready' ? `O ${computer} respondeu${trip.answeredAtUtcMs === null ? '' : ` às ${formatTime(trip.answeredAtUtcMs)}`}.`
        : phase === 'waiting' ? `Esperando resposta${trip.deadlineUtcMs === null ? '' : ` até ${formatTime(trip.deadlineUtcMs)}`}. Ligar e entrar na conta pode demorar.`
          : phase === 'silent' ? 'Não respondeu a tempo. Confira se ele ligou, se a conta foi aberta e se o SYNC está em execução.'
            : stopped && woken ? 'Você cancelou a espera.' : '' },
    { id: 'open', label: 'Abrir o acesso remoto', state: phase === 'ready' ? 'now' : stopped || phase === 'silent' || phase === 'unwakeable' ? 'skipped' : 'next',
      detail: phase === 'ready' ? 'Falta você pedir o acesso. Ele começa quando o outro computador aceitar.' : '' },
  ];
}

export const stepStates: Record<Step['state'], string> = { done: 'Confirmado', sent: 'Enviado', now: 'Agora', next: 'Depois', failed: 'Sem confirmação', skipped: 'Não aconteceu' };
