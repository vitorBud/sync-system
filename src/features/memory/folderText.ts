import type { Folder, SkipReason } from './indexTypes.ts';

const reasons: Record<SkipReason, [one: string, many: string]> = {
  excluded: ['pasta está nas suas exclusões', 'pastas estão nas suas exclusões'],
  hidden: ['pasta oculta', 'pastas ocultas'],
  generated: ['pasta de programa, cache ou código gerado', 'pastas de programa, cache ou código gerado'],
  protected: ['pasta com nome de senha, chave ou perfil', 'pastas com nome de senha, chave ou perfil'],
  linked: ['atalho ou pasta redirecionada', 'atalhos ou pastas redirecionadas'],
  permission: ['pasta sem permissão do sistema', 'pastas sem permissão do sistema'],
  depth: ['pasta além de 32 níveis', 'pastas além de 32 níveis'],
  limit: ['ponto em que a leitura parou', 'pontos em que a leitura parou'],
};
const limitText = 'A leitura parou no limite de 50 mil arquivos por pasta. Autorize uma subpasta para cobrir o resto.';

export function skipText(reason: SkipReason, total: number) {
  const words = reasons[reason];
  if (!words) return `${total} fora da busca`;
  return reason === 'limit' ? limitText : `${total} ${words[total === 1 ? 0 : 1]}`;
}

export function skippedTotal(folder: Folder) {
  return folder.skipped.reduce((total, item) => item.reason === 'limit' ? total : total + item.total, 0);
}

export function sharedText(folder: Folder, computers: number | undefined) {
  if (!folder.search) return 'Ligue a busca para poder compartilhar.';
  if (computers === undefined) return 'Consultando…';
  return computers === 0 ? 'Não compartilhada.'
    : `Compartilhada com ${computers} ${computers === 1 ? 'computador' : 'computadores'}.`;
}
