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

/** Versão curta, para listas estreitas. */
export function pendingSummary(worktree?: GitWorktree | null) {
  if (!worktree) return '';
  const changes = worktree.conflicted + worktree.staged + worktree.unstaged + worktree.untracked;
  return [
    plural(changes, 'mudança local', 'mudanças locais'),
    plural(worktree.ahead ?? 0, 'commit por enviar', 'commits por enviar'),
  ].filter(Boolean).join(' · ');
}
