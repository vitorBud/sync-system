import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';
import type { Draft, FileRef, Rule } from './rules';

type Named = { id: string; name: string };
export type Running = { run: string; rule: string; step: number; total: number };
export type RuleView = Rule & {
  enabled: boolean;
  /** Identifica o conteúdo mostrado. A autorização vale só para ele. */
  digest: string;
  sensitive: number[];
  missing: number[];
  skipped: { atUtcMs: number; unknown: boolean } | null;
};
export type Overview = {
  enabled: boolean; pollSecs: number; retentionDays: number; rules: RuleView[];
  /** Regras de outra versão do SYNC. Ficam guardadas e nunca rodam. */
  preserved: Named[];
  networks: Named[]; applications: Named[]; running: Running[]; canShutDown: boolean;
};
export type Question = { id: string; name: string; text: string; file: string | null; seconds: number; expiresAtUtcMs: number };
/** `null` quer dizer que não foi possível conferir. */
export type Preview = {
  conditions: (boolean | null)[][]; wouldRun: boolean | null; steps: { sensitive: boolean; problem: string | null }[];
};
export type RunEntry = {
  id: string; rule: string; name: string; cause: string; startedAtUtcMs: number; finishedAtUtcMs: number | null;
  state: string; steps: { task: string; state: string; message: string; attempts: number }[];
};

const empty: Overview = {
  enabled: true, pollSecs: 15, retentionDays: 30, rules: [], preserved: [], networks: [], applications: [],
  running: [], canShutDown: false,
};

export const automationsApi = {
  overview: async () => native ? invoke<Overview>('automations_overview') : empty,
  live: () => invoke<{ running: Running[]; questions: Question[] }>('automations_live'),
  history: async () => native ? invoke<RunEntry[]>('automation_history') : [],
  clearHistory: () => invoke<void>('clear_automation_history', { confirmed: true }),
  save: (draft: Draft) => invoke<string>('automation_save', { draft }),
  enable: (id: string, enabled: boolean) => invoke<Overview>('automation_enable', { id, enabled }),
  authorize: (id: string, digest: string) => invoke<Overview>('automation_authorize', { id, digest, confirmed: true }),
  remove: (id: string) => invoke<Overview>('automation_remove', { id, confirmed: true }),
  discard: (id: string) => invoke<Overview>('automation_discard', { id, confirmed: true }),
  preferences: (enabled: boolean, pollSecs: number, retentionDays: number) =>
    invoke<Overview>('automation_preferences', { enabled, pollSecs, retentionDays }),
  preview: (draft: Draft) => invoke<Preview>('automation_preview', { draft }),
  run: (id: string, confirmed: boolean) => invoke<void>('automation_run', { id, confirmed }),
  cancel: (run: string) => invoke<void>('automation_cancel', { run }),
  answer: (id: string, accept: boolean) => invoke<void>('automation_answer', { id, accept }),
  addNetwork: (name: string) => invoke<Overview>('automation_add_network', { name }),
  removeNetwork: (id: string) => invoke<Overview>('automation_remove_network', { id }),
  pickApplication: () => invoke<string | null>('automation_pick_application'),
  pickFile: () => invoke<{ file: FileRef; name: string } | null>('automation_pick_file'),
};

export function automationError(cause: unknown) {
  return typeof cause === 'string' && cause ? cause : 'As automações não responderam. Tente de novo.';
}
