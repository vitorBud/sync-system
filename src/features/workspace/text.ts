import { formatSize } from '../connect/transferText.ts';
import type { GitContext, Halt, Kept, LinkState, Offer, OtherGit, Plan, SharedLink, Skip, Space } from './api.ts';

export const count = (value: number, one: string, many: string) => value === 1 ? `1 ${one}` : `${value.toLocaleString('pt-BR')} ${many}`;
export const files = (value: number) => count(value, 'arquivo', 'arquivos');

/** De onde continuar: uma entrada por projeto, com o computador em que a pessoa mexeu por último. */
export function continuations(offers: readonly Offer[]) {
  const newest = new Map<string, Offer>();
  for (const offer of offers) {
    const known = newest.get(offer.id);
    if (!known || offer.context.atUtcMs > known.context.atUtcMs) newest.set(offer.id, offer);
  }
  return [...newest.values()].sort((a, b) => b.context.atUtcMs - a.context.atUtcMs);
}

/** O estado do Git em poucas palavras. O que não foi lido não vira zero. */
export function gitFacts(git: Pick<GitContext, 'pending' | 'unsent' | 'behind'>) {
  return [
    git.pending === null ? 'Alterações não lidas' : git.pending ? count(git.pending, 'alteração sem commit', 'alterações sem commit') : 'Sem alterações pendentes',
    git.unsent ? count(git.unsent, 'commit não enviado', 'commits não enviados') : '',
    git.behind ? count(git.behind, 'commit do servidor por trazer', 'commits do servidor por trazer') : '',
  ].filter(Boolean);
}

/** O que ainda separa a pessoa de continuar aqui. */
export function steps(offer: Offer, space?: Pick<Space, 'branch' | 'links' | 'conflicts' | 'missing' | 'paused'>): string[] {
  const list: string[] = [];
  const git = offer.context.git;
  if (!space) list.push('Escolher onde o projeto fica neste computador.');
  if (!offer.sends) list.push('Ligar lá o envio dos arquivos para este computador. Por enquanto só dá para ver onde você parou.');
  if (space?.paused) list.push('Retomar a sincronização, que está em pausa aqui.');
  if (space && (space.conflicts || space.missing)) list.push('Decidir o que está pendente neste projeto.');
  if (space && git?.branch && space.branch && git.branch !== space.branch) list.push('Trocar para a mesma branch. A troca de arquivos espera até lá.');
  if (git?.unsent) list.push(`Enviar ${count(git.unsent, 'commit', 'commits')} pelo Git lá, e buscar aqui. O histórico não vai junto com os arquivos.`);
  const link = space?.links.find(item => item.peer === offer.peer);
  if (space && offer.sends && !link?.receives) list.push('Ligar aqui o recebimento desse computador.');
  if (link?.state?.kind === 'preview') list.push('Conferir a prévia da primeira cópia.');
  if (link?.receives && offer.sends && link.state?.kind === 'done' && link.state.left > 0) list.push(`Receber ${files(link.state.left)} que ${link.state.left === 1 ? 'ficou' : 'ficaram'} para a próxima tentativa.`);
  return list;
}

/** Quantas decisões esperam a pessoa neste projeto. */
export function decisions(space: Pick<Space, 'missing' | 'conflicts' | 'links'>) {
  return (space.missing ? 1 : 0) + space.conflicts
    + space.links.filter(link => link.receives && (link.state?.kind === 'preview' || link.state?.kind === 'deletions')).length;
}

export const directions = [
  { id: 'both', name: 'Nos dois sentidos', help: 'As mudanças de cada um chegam ao outro.', sends: true, receives: true },
  { id: 'sends', name: 'Só daqui para lá', help: 'O outro recebe. Nada muda neste computador.', sends: true, receives: false },
  { id: 'receives', name: 'Só de lá para cá', help: 'Este computador recebe. Seus arquivos não saem daqui.', sends: false, receives: true },
  { id: 'none', name: 'Só mostrar onde parei', help: 'O outro vê branch, pendências, nomes dos últimos arquivos, links e a sua anotação. Nenhum arquivo é copiado.', sends: false, receives: false },
] as const;
export type Direction = typeof directions[number]['id'];
export const directionOf = (link: Pick<SharedLink, 'sends' | 'receives'>) =>
  directions.find(item => item.sends === link.sends && item.receives === link.receives)!;

const halts: Record<Halt, [string, string]> = {
  gitBusy: ['O Git está no meio de uma operação aqui. A troca volta quando ela terminar.', 'O Git está no meio de uma operação lá. A troca volta quando ela terminar.'],
  decision: ['Uma decisão sua está pendente aqui.', 'Uma decisão está pendente no outro computador. Abra o Workspace nele.'],
  unavailable: ['A pasta não está acessível aqui, ou tem arquivos demais.', 'A pasta não está acessível no outro computador, ou tem arquivos demais.'],
  paused: ['Em pausa aqui.', 'Em pausa no outro computador.'],
};
export const haltText = (reason: Halt, there = false) => halts[reason][there ? 1 : 0];

export function stateText(state: LinkState): string {
  switch (state.kind) {
    case 'preview': return 'Prévia pronta. Nada foi copiado ainda.';
    case 'done': return state.left ? `${count(state.left, 'arquivo ficou', 'arquivos ficaram')} para a próxima tentativa: em uso, alterado no meio ou recusado.` : 'O que havia lá já está aqui.';
    case 'deletions': return `${files(state.count)} de ${state.total.toLocaleString('pt-BR')} ${state.count === 1 ? 'sumiu' : 'sumiram'} lá. Nada foi excluído aqui.`;
    case 'branches': return `As branches são diferentes: ${state.here} aqui, ${state.there} lá. A troca espera, para não misturar os dois trabalhos.`;
    case 'halted': return haltText(state.reason, state.there);
    case 'denied': return 'O outro computador não está enviando este projeto para cá. Ligue o envio lá.';
    case 'noSpace': return 'Falta espaço neste disco para receber os arquivos. Nada foi copiado.';
    case 'tooMany': return 'O projeto tem arquivos demais no outro computador. Tire subpastas da sincronização lá.';
    case 'interrupted': return 'A conexão caiu no meio. O que chegou inteiro ficou, e o resto continua sozinho.';
  }
}

/** Uma frase sobre a ligação. Só diz que recebeu quando a troca terminou. */
export function linkText(link: SharedLink, space: Pick<Space, 'paused'>, there?: Pick<Offer, 'receives'>): { text: string; tone: 'ok' | 'wait' | 'idle' | 'attention' } {
  if (link.supported === false) return { text: 'Precisa de uma versão mais nova do SYNC.', tone: 'idle' };
  if (!link.allowed) return { text: 'O pareamento foi refeito. Escolha de novo o que dividir.', tone: 'attention' };
  if (space.paused) return { text: halts.paused[0], tone: 'idle' };
  if (link.progress) return {
    tone: 'wait', text: link.progress.total ? `Recebendo ${link.progress.done.toLocaleString('pt-BR')} de ${files(link.progress.total)} · ${formatSize(link.progress.doneBytes)} de ${formatSize(link.progress.bytes)}` : 'Comparando os arquivos…',
  };
  if (link.receives && link.state && (link.state.kind === 'preview' || link.state.kind === 'deletions')) return { text: stateText(link.state), tone: 'attention' };
  if (!link.responding) return { text: 'Sem comunicação recente. A troca volta quando ele responder.', tone: 'idle' };
  if (link.sends && !there) return { text: 'Falta escolher a pasta lá, em Workspace, Continuar aqui.', tone: 'wait' };
  if (!link.receives) return { text: !link.sends ? 'O outro só vê onde você parou.' : there!.receives ? 'Este computador envia. O andamento aparece no outro.'
    : 'Este computador envia, mas o outro ainda não recebe. Ligue o recebimento lá.', tone: link.sends && !there!.receives ? 'wait' : 'idle' };
  if (!link.state) return { text: 'Aguardando a primeira comparação.', tone: 'wait' };
  return { text: stateText(link.state), tone: link.state.kind === 'done' && !link.state.left ? 'ok' : 'attention' };
}

/** As linhas da prévia. O que não acontece não aparece. */
export function planLines(plan: Plan) {
  const has = (value: number, one: string, many: string) => value ? [count(value, one, many)] : [];
  const lines = [
    ...has(plan.receive - plan.replace, 'arquivo novo chega', 'arquivos novos chegam'),
    ...has(plan.replace, 'arquivo daqui é trocado pela versão de lá', 'arquivos daqui são trocados pelas versões de lá'),
    ...has(plan.delete, 'arquivo sai daqui', 'arquivos saem daqui'),
    ...has(plan.conflicts, 'arquivo diferente nos dois: as duas versões ficam, e você escolhe', 'arquivos diferentes nos dois: as duas versões ficam, e você escolhe'),
    ...has(plan.same, 'arquivo já é igual', 'arquivos já são iguais'),
    ...has(plan.onlyHere, 'arquivo só existe aqui e continua aqui', 'arquivos só existem aqui e continuam aqui'),
    ...has(plan.refused, 'arquivo não pode vir: nome, tamanho ou tipo que este computador não aceita', 'arquivos não podem vir: nome, tamanho ou tipo que este computador não aceita'),
    ...plan.receive ? [`${formatSize(plan.receiveBytes)} para copiar`] : [],
  ];
  return lines.length ? lines : ['As duas pastas estão vazias.'];
}

export const skips: { id: Skip; title: string; help: string }[] = [
  { id: 'secret', title: 'Chaves, senhas e .env', help: 'Nunca saem deste computador. Leve-os por um gerenciador de senhas.' },
  { id: 'suspect', title: 'Podem ter uma credencial', help: 'O começo do arquivo parece ter uma chave ou um token. Confira cada um antes de liberar.' },
  { id: 'git', title: 'Histórico do Git', help: 'Só o próprio Git leva o histórico de um computador para o outro.' },
  { id: 'editor', title: 'Ajustes do editor', help: 'Podem mandar o editor executar comandos.' },
  { id: 'generated', title: 'Dependências e compilação', help: 'O projeto cria de novo em cada computador.' },
  { id: 'link', title: 'Atalhos', help: 'Podem apontar para fora do projeto.' },
  { id: 'name', title: 'Nomes que não valem nos dois sistemas', help: 'Renomeie para sincronizar.' },
  { id: 'clash', title: 'Nomes que só mudam em maiúsculas ou acentos', help: 'Seriam o mesmo arquivo em outro sistema. Renomeie um deles.' },
  { id: 'tooLarge', title: 'Acima do limite de tamanho', help: 'O limite por arquivo fica em Ajustes.' },
  { id: 'tooMany', title: 'Acima do limite de arquivos', help: 'O projeto passou de 20 mil arquivos.' },
  { id: 'cloud', title: 'Só na nuvem', help: 'Ler baixaria o arquivo.' },
  { id: 'otherDisk', title: 'Em outro disco', help: 'O Workspace fica no disco da pasta.' },
  { id: 'unreadable', title: 'Sem leitura', help: 'Falta permissão, ou o arquivo está em uso.' },
];

const events: Record<string, string> = {
  shared: 'Você escolheu o que dividir', unshared: 'Você parou de dividir', started: 'Você confirmou a primeira cópia',
  received: 'Chegou', updated: 'Trocado pela versão nova', deleted: 'Saiu daqui, com cópia guardada', renamed: 'Renomeado',
  conflict: 'Diferente nos dois lados. As duas versões ficaram guardadas', settled: 'Conflito encerrado: as versões ficaram iguais',
  keptMine: 'Você ficou com a versão daqui', keptTheirs: 'Você ficou com a outra versão', keptBoth: 'Você ficou com as duas versões',
  restored: 'Recuperado', missingDeleted: 'Você confirmou as exclusões daqui', missingRestored: 'Você pediu de volta o que sumiu daqui',
  deletionsAccepted: 'Você aceitou as exclusões de lá', deletionsRefused: 'Você recusou as exclusões de lá',
  allowed: 'Você liberou o arquivo', blocked: 'Você bloqueou o arquivo de novo', gitPushed: 'Commits enviados pelo Git', gitFetched: 'Commits buscados pelo Git',
};
export const eventText = (kind: string) => events[kind] ?? 'Atividade';

export const keptText: Record<Kept['reason'], string> = {
  deleted: 'Excluído no outro computador', replaced: 'Versão que havia aqui', refused: 'Versão que você não escolheu',
};

export function relationText({ sameBranch, relation }: Pick<OtherGit, 'sameBranch' | 'relation'>) {
  if (!sameBranch) return 'Em outra branch.';
  switch (relation.kind) {
    case 'same': return 'No mesmo commit.';
    case 'ahead': return `Este computador está ${count(relation.count, 'commit', 'commits')} à frente.`;
    case 'behind': return `O outro está ${count(relation.count, 'commit', 'commits')} à frente.`;
    case 'diverged': return `Os dois avançaram: ${count(relation.here, 'commit só aqui', 'commits só aqui')} e ${count(relation.there, 'só lá', 'só lá')}.`;
    case 'unknown': return 'Não dá para comparar: nenhum commit recente em comum.';
  }
}

export const limits = [[10, '10 MiB'], [100, '100 MiB'], [500, '500 MiB'], [1024, '1 GiB'], [4096, '4 GiB']].map(([size, name]) =>
  ({ bytes: (size as number) * 1024 * 1024, name: name as string }));

/** Só o que foi pedido ao sistema. Nada disso confirma que um programa abriu. */
export function reopenText({ asked, failed }: { asked: number; failed: readonly string[] }) {
  const text = `Pedi ao sistema para abrir ${count(asked, 'item', 'itens')}.`;
  return failed.length ? { text: `${text} Não encontrei: ${failed.join(', ')}.`, error: true } : { text, error: false };
}
