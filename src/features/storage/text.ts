import { formatSize } from '../connect/transferText.ts';
import type { Category, Drive, Entry, FolderProblem, Group, Point, Progress, Reason, Refused, Sizes, Skip, Verdict } from './api.ts';

export const categoryNames: Record<Category, string> = {
  images: 'Imagens', videos: 'Vídeos', audio: 'Áudio', documents: 'Documentos', archives: 'Compactados', installers: 'Instaladores',
  applications: 'Aplicativos', projects: 'Projetos', games: 'Jogos', caches: 'Caches', other: 'Outros',
};

export const groups: { id: Group; name: string; help: string; empty: string }[] = [
  { id: 'candidate', name: 'Candidatos', help: 'Podem ser refeitos ou têm outra cópia igual. Confira a evidência antes de escolher.', empty: 'Nenhum candidato à limpeza nesta análise.' },
  { id: 'review', name: 'Para revisar', help: 'O SYNC não sabe se você ainda precisa deles. Só você pode dizer.', empty: 'Nada para revisar nesta análise.' },
  { id: 'keep', name: 'Não remover', help: 'Ocupam espaço, mas o SYNC não mexe neles.', empty: 'Nenhum item grande protegido nesta análise.' },
];

const count = (value: number, one: string, many: string) => value === 1 ? `1 ${one}` : `${value.toLocaleString('pt-BR')} ${many}`;
export const itemsText = (value: number) => count(value, 'item', 'itens');
const daysText = (days: number) => count(days, 'dia', 'dias');

export function reasonText(reason: Reason): string {
  switch (reason.kind) {
    case 'large': return 'Arquivo grande';
    case 'oldDownload': return `Em Downloads há ${daysText(reason.days)}`;
    case 'installer': return `Instalador em Downloads há ${daysText(reason.days)}`;
    case 'partial': return `Download que não terminou, parado há ${daysText(reason.days)}`;
    case 'temporary': return `Arquivo temporário sem uso há ${daysText(reason.days)}`;
    case 'log': return `Registro antigo de programa, sem mudanças há ${daysText(reason.days)}`;
    case 'cache': return `Cache de ${reason.tool}. O programa cria de novo quando precisar`;
    case 'generated': return `Pasta que ${reason.tool} monta de novo. ${reason.idleDays ? `Projeto sem mudanças há ${daysText(reason.idleDays)}` : 'Projeto mexido há pouco'}`;
    case 'idleProject': return `Projeto sem mudanças há ${daysText(reason.days)}. O SYNC não remove projetos`;
    case 'twin': return `Conteúdo idêntico em ${count(reason.copies, 'arquivo', 'arquivos')}${reason.spare ? '. Esta cópia está em Downloads e há outra fora de lá' : ''}`;
    case 'game': return 'Jogo instalado. Remova pela loja dele';
    case 'application': return 'Aplicativo. Desinstale pelo sistema';
    case 'inProject': return 'Faz parte de um projeto';
    case 'synced': return 'Fica numa pasta de nuvem: remover aqui remove dos outros aparelhos';
    case 'sharedBlocks': return 'Divide o espaço com outra cópia e libera pouco';
  }
}

export function refusedText(refused: Refused): string {
  switch (refused) {
    case 'gone': return 'Não está mais no lugar.';
    case 'changed': return 'Mudou depois da análise. Analise de novo para conferir.';
    case 'protected': return 'Está num lugar protegido.';
    case 'folderUnavailable': return 'A pasta não está autorizada ou o disco não está conectado.';
    case 'lastCopy': return 'Nenhuma outra cópia igual ficaria no computador.';
    case 'trashRefused': return 'O sistema não aceitou na Lixeira. Nada foi apagado.';
    case 'stopped': return 'Você parou antes deste item.';
  }
}

/** Só diz que um item foi movido quando ele saiu do lugar. */
export function cleanedText(verdicts: readonly Verdict[]) {
  const moved = verdicts.filter(item => !item.refused);
  const stayed = verdicts.length - moved.length;
  if (!moved.length) return { text: 'Nada foi movido.', error: true };
  const frees = moved.reduce((sum, item) => sum + item.frees, 0);
  return {
    text: `${count(moved.length, 'item foi', 'itens foram')} para a Lixeira.${frees ? ` Esvazie a Lixeira para liberar até ${formatSize(frees)}.` : ''}`
      + (stayed ? ` ${count(stayed, 'item ficou', 'itens ficaram')} onde ${stayed === 1 ? 'estava' : 'estavam'}.` : ''),
    error: stayed > 0,
  };
}

export const folderProblems: Record<FolderProblem, string> = {
  unavailable: 'Não encontrada agora. O disco pode estar desconectado.',
  protected: 'Não pode mais ser analisada.', linked: 'Virou um atalho para outro lugar.', notFixed: 'O disco não é fixo.',
  outsideHome: 'Fica fora da sua pasta pessoal.', alreadyIncluded: 'Já faz parte de outra pasta.',
};

const skips: Record<Skip, [string, string]> = {
  protected: ['pasta protegida', 'pastas protegidas'], linked: ['atalho', 'atalhos'], cloud: ['pasta só na nuvem', 'pastas só na nuvem'],
  permission: ['pasta sem permissão de leitura', 'pastas sem permissão de leitura'], otherDisk: ['item de outro disco', 'itens de outro disco'],
  depth: ['pasta funda demais', 'pastas fundas demais'],
};
export function skippedText(skipped: Partial<Record<Skip, number>>, cloudFiles: number) {
  const parts = (Object.keys(skips) as Skip[]).flatMap(key => skipped[key] ? [count(skipped[key], ...skips[key])] : []);
  if (cloudFiles) parts.push(count(cloudFiles, 'arquivo só na nuvem', 'arquivos só na nuvem'));
  return parts.length ? `Ficaram de fora: ${parts.join(', ')}.` : '';
}

export function progressText(progress: Progress) {
  if (progress.phase === 'reading') return `${count(progress.files, 'arquivo lido', 'arquivos lidos')} · ${formatSize(progress.bytes)}`;
  return `Comparando arquivos do mesmo tamanho · ${formatSize(progress.compared)} de ${formatSize(progress.compareTotal)}`;
}

export function ranked(sizes: Sizes) {
  return (Object.entries(sizes) as [Category, number][]).filter(([, bytes]) => bytes > 0).sort((a, b) => b[1] - a[1]);
}

/** Muda com o total das análises guardadas, e diz isso também em texto. */
export function growthText(points: readonly Point[], day: (atUtcMs: number) => string) {
  if (points.length < 2) return 'A próxima análise mostra quanto mudou.';
  const change = points[points.length - 1].bytes - points[0].bytes;
  if (Math.abs(change) < 1024 * 1024) return `Quase não mudou desde ${day(points[0].atUtcMs)}.`;
  return `${change > 0 ? 'Cresceu' : 'Diminuiu'} ${formatSize(Math.abs(change))} desde ${day(points[0].atUtcMs)}.`;
}

/** No Windows o nome é a letra. No macOS, o nome que a pessoa deu ao disco. */
export function driveName(drive: Pick<Drive, 'system' | 'label'>) {
  if (drive.system) return drive.label ? `Disco do sistema (${drive.label})` : 'Disco do sistema';
  return `Disco ${drive.label ?? ''}`.trim();
}

/** Separa o que pode sair sem perda do que a pessoa precisa conferir. */
export function leftovers(drives: readonly Drive[]) {
  const items = drives.flatMap(drive => drive.result?.items ?? []);
  const sum = (safe: boolean) => items.reduce((total, item) => item.safe === safe ? total + item.frees : total, 0);
  return { safe: sum(true), check: sum(false) };
}

export function leftoversText({ safe, check }: ReturnType<typeof leftovers>) {
  if (!safe && !check) return 'Nada para apagar aqui.';
  return [safe && `${formatSize(safe)} seguros de apagar`, check && `${formatSize(check)} para conferir`].filter(Boolean).join(' · ');
}

/** Pasta em que o item está. O caminho inteiro fica atrás da proteção. */
export const nearest = (entry: Pick<Entry, 'place'>) => entry.place.split(' › ').at(-1) ?? '';
