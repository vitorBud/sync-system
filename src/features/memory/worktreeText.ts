import type { GitWorktree } from './types.ts';

const plural = (count: number, one: string, many: string) => count ? `${count} ${count === 1 ? one : many}` : '';

/** O que falta registrar, resolver ou enviar. Vazio quando não há nada pendente. */
export function pendingWork(worktree?: GitWorktree | null) {
  if (!worktree) return '';
  return [
    plural(worktree.conflicted, 'conflito', 'conflitos'),
    plural(worktree.staged, 'arquivo preparado', 'arquivos preparados'),
    plural(worktree.unstaged, 'alteração não preparada', 'alterações não preparadas'),
    plural(worktree.untracked, 'arquivo novo', 'arquivos novos'),
    plural(worktree.ahead ?? 0, 'commit por enviar', 'commits por enviar'),
  ].filter(Boolean).join(' · ');
}

/** Por que os números podem não ser todos. Vazio quando a leitura foi completa. */
export function partialReading(worktree: GitWorktree) {
  if (!worktree.incomplete) return '';
  const uncertain = worktree.uncertain ?? 0;
  if (!uncertain) return 'Leitura parcial. Um submódulo, um arquivo inacessível ou o tamanho do repositório impediu a contagem completa. Confira com git status.';
  return `Leitura parcial. ${plural(uncertain, 'arquivo tem', 'arquivos têm')} outra data e o mesmo tamanho. O SYNC não lê o conteúdo, então não confirma se ${uncertain === 1 ? 'mudou' : 'mudaram'}.`;
}

/** Versão curta, para listas estreitas. */
export function pendingSummary(worktree?: GitWorktree | null) {
  if (!worktree) return '';
  const changes = worktree.conflicted + worktree.staged + worktree.unstaged + worktree.untracked;
  return [
    plural(changes, 'mudança local', 'mudanças locais'),
    plural(worktree.ahead ?? 0, 'commit por enviar', 'commits por enviar'),
  ].filter(Boolean).join(' · ');
}
