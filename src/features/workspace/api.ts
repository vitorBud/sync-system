import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window.ts';

export type Halt = 'gitBusy' | 'decision' | 'unavailable' | 'paused';
export type Skip = 'git' | 'secret' | 'suspect' | 'editor' | 'generated' | 'link' | 'name' | 'clash' | 'tooLarge' | 'tooMany' | 'cloud' | 'otherDisk' | 'unreadable';
export type Plan = {
  /** Inclui os que trocam um arquivo daqui. */
  receive: number; receiveBytes: number; replace: number; delete: number; conflicts: number; same: number;
  /** Só existem neste computador. */
  onlyHere: number;
  refused: number;
};
/** Como está a troca com um computador, do ponto de vista de quem recebe. */
export type LinkState = { kind: 'preview'; plan: Plan }
  | { kind: 'done'; received: number; left: number }
  | { kind: 'deletions'; count: number; total: number; set: string }
  | { kind: 'branches'; here: string; there: string }
  | { kind: 'halted'; there: boolean; reason: Halt }
  | { kind: 'denied' | 'noSpace' | 'tooMany' | 'interrupted' };
export type SharedLink = {
  peer: string; name: string; responding: boolean; supported: boolean | null; allowed: boolean; sends: boolean; receives: boolean;
  started: boolean; state: LinkState | null; atUtcMs: number | null;
  progress: { done: number; total: number; doneBytes: number; bytes: number } | null;
};
export type ShelfItem = { id: string; kind: 'application' | 'link'; label: string; url: string | null };
export type Space = {
  id: string; name: string; path: string; files: number; bytes: number; readAtUtcMs: number | null; branch: string | null;
  editor: boolean; note: string | null; paused: boolean; largest: number; missing: number; halt: Halt | null;
  skipped: Partial<Record<Skip, number>>; links: SharedLink[]; conflicts: number; kept: number; keptBytes: number; shelf: ShelfItem[];
};
export type WorkspacePeer = { fingerprint: string; name: string; responding: boolean; supported: boolean | null };
export type GitContext = { branch: string | null; commits: string[]; pending: number | null; unsent: number | null; behind: number | null };
/** O que outro computador mostrou. Continua aqui mesmo quando ele não responde mais. */
export type Offer = {
  peer: string; peerName: string; responding: boolean; receivedAtUtcMs: number; joined: boolean;
  id: string; name: string; sends: boolean; receives: boolean;
  context: { atUtcMs: number; git: GitContext | null; recent: string[]; note: string | null; links: { label: string; url: string }[] };
};
export type Overview = { spaces: Space[]; peers: WorkspacePeer[]; offers: Offer[] };
export type Conflict = { id: string; path: string; peer: string; atUtcMs: number; hereBytes: number | null; thereBytes: number | null };
export type Kept = { id: string; path: string; size: number; reason: 'deleted' | 'replaced' | 'refused'; peer: string | null; atUtcMs: number };
export type HistoryEvent = { atUtcMs: number; peer: string | null; kind: string; path: string | null };
export type Details = {
  folders: { path: string; included: boolean }[]; skipped: { path: string; reason: Skip }[]; allowed: string[];
  conflicts: Conflict[]; kept: Kept[]; history: HistoryEvent[];
};
export type Relation = { kind: 'same' | 'unknown' } | { kind: 'ahead' | 'behind'; count: number } | { kind: 'diverged'; here: number; there: number };
export type OtherGit = {
  peer: string; name: string; receivedAtUtcMs: number; branch: string | null; sameBranch: boolean; relation: Relation;
  pending: number | null; unsent: number | null;
};
export type GitView = {
  branch: string | null; pending: number | null; unsent: number | null; behind: number | null;
  commits: { hash: string; subject: string | null }[]; others: OtherGit[];
};
export type GitRoute = { branch: string; host: string; token: string };
export type Pick = 'mine' | 'theirs' | 'both';

export const workspaceApi = {
  overview: async (): Promise<Overview> => native ? invoke<Overview>('workspace_overview') : { spaces: [], peers: [], offers: [] },
  details: (id: string) => invoke<Details>('workspace_details', { id }),
  /** `null` quando a pessoa fecha o seletor sem escolher. */
  add: () => invoke<string | null>('workspace_add'),
  join: (peer: string, id: string) => invoke<boolean>('workspace_join', { peer, id }),
  remove: (id: string) => invoke<void>('workspace_remove', { id }),
  save: ({ id, name, note, editor, largest }: { id: string } & globalThis.Pick<Space, 'name' | 'note' | 'editor' | 'largest'>) =>
    invoke<void>('workspace_save', { id, name, note, editor, largest }),
  pause: (id: string, paused: boolean) => invoke<void>('workspace_pause', { id, paused }),
  share: (id: string, peer: string, sends: boolean, receives: boolean) => invoke<void>('workspace_share', { id, peer, sends, receives }),
  unshare: (id: string, peer: string) => invoke<void>('workspace_unshare', { id, peer }),
  begin: (id: string, peer: string) => invoke<void>('workspace_begin', { id, peer }),
  syncNow: (id: string) => invoke<void>('workspace_sync_now', { id }),
  exclude: (id: string, path: string, excluded: boolean) => invoke<void>('workspace_exclude', { id, path, excluded }),
  /** Libera, ou bloqueia de novo, um arquivo que parece ter uma credencial. */
  allow: (id: string, path: string, allowed: boolean) => invoke<void>('workspace_allow', { id, path, allowed }),
  resolve: (conflict: string, pick: Pick) => invoke<void>('workspace_resolve', { conflict, pick }),
  settleMissing: (id: string, remove: boolean) => invoke<void>('workspace_settle_missing', { id, delete: remove }),
  settleDeletions: (id: string, peer: string, set: string, remove: boolean) =>
    invoke<void>('workspace_settle_deletions', { id, peer, set, delete: remove }),
  /** O caminho em que o arquivo voltou. */
  restore: (kept: string) => invoke<string>('workspace_restore', { kept }),
  forgetKept: (kept: string) => invoke<void>('workspace_forget_kept', { kept }),
  reveal: (conflict: string) => invoke<void>('workspace_reveal', { conflict }),
  reopen: (id: string) => invoke<{ asked: number; failed: string[] }>('workspace_reopen', { id }),
  open: (id: string, editor: boolean, item?: string) => invoke<void>('workspace_open', { id, editor, item: item ?? null }),
  addLink: (id: string, label: string, url: string) => invoke<void>('workspace_add_link', { id, label, url }),
  adoptLink: (id: string, peer: string, url: string) => invoke<void>('workspace_adopt_link', { id, peer, url }),
  addApplication: (id: string) => invoke<boolean>('workspace_add_application', { id }),
  unshelve: (id: string, item: string) => invoke<void>('workspace_unshelve', { id, item }),
  /** `null` quando a pasta não é um repositório. */
  git: (id: string) => invoke<GitView | null>('workspace_git', { id }),
  gitRoute: (id: string) => invoke<GitRoute>('workspace_git_route', { id }),
  gitRun: (id: string, token: string, push: boolean) => invoke<void>('workspace_git_run', { id, token, push }),
};

export function workspaceError(cause: unknown) {
  return typeof cause === 'string' && cause ? cause : 'O Workspace não respondeu. Tente de novo.';
}
