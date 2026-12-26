import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';

export type Kind = 'text' | 'link' | 'image';
export type Shortcut = 'c' | 'e' | 's';
export type Refusal = 'empty' | 'hidden' | 'received' | 'blockedApplication' | 'secret' | 'tooLarge' | 'unsupported' | 'needsPermission' | 'busy';
export type Outcome = 'applied' | 'duplicate' | 'notAllowed' | 'paused' | 'tooLarge' | 'expired' | 'busy' | 'refused' | 'unreachable'
  | 'updateRequired' | 'unconfirmed' | 'cancelled' | 'received' | 'kept' | 'repeating';
export type Choices = {
  enabled: boolean; automatic: boolean; images: boolean; history: boolean; keepHours: number; shortcut: Shortcut | null;
};
export type Application = { id: string; name: string };
export type ClipboardPeer = {
  fingerprint: string; name: string; send: boolean; receive: boolean; responding: boolean;
  /** `null` enquanto o outro computador não disse o que sabe fazer. */
  supported: boolean | null;
};
export type Activity = { atUtcMs: number; kind: Kind | null; peer: string | null; outcome: Outcome; refusal: Refusal | null };
export type Overview = Choices & {
  blocked: Application[]; pausedUntilUtcMs: number | null; paused: boolean; issue: string | null;
  access: 'allowed' | 'asks' | 'denied'; historyAvailable: boolean; peers: ClipboardPeer[]; activity: Activity[];
};
export type Delivery = { fingerprint: string; outcome: Outcome };
export type Entry = { id: string; kind: Kind; size: number; origin: string | null; atUtcMs: number; pinned: boolean };
export type Revealed = { kind: 'text'; text: string; cut: boolean } | { kind: 'image'; source: string };

const empty: Overview = {
  enabled: false, automatic: false, images: true, history: false, keepHours: 24, shortcut: null, blocked: [], pausedUntilUtcMs: null,
  paused: false, issue: null, access: 'allowed', historyAvailable: true, peers: [], activity: [],
};

export const clipboardApi = {
  overview: async () => native ? invoke<Overview>('clipboard_overview') : empty,
  choose: (choices: Choices) => invoke<Overview>('clipboard_choose', { choices }),
  pause: (minutes: number | null) => invoke<Overview>('clipboard_pause', { minutes }),
  resume: () => invoke<Overview>('clipboard_resume'),
  allow: (fingerprint: string, send: boolean, receive: boolean) => invoke<Overview>('clipboard_allow', { fingerprint, send, receive }),
  send: (fingerprint: string | null) => invoke<Delivery[]>('clipboard_send', { fingerprint }),
  applications: () => invoke<Application[]>('clipboard_applications'),
  block: (application: Application) => invoke<Overview>('clipboard_block', { application }),
  unblock: (id: string) => invoke<Overview>('clipboard_unblock', { id }),
  history: async (search: string) => native ? invoke<Entry[]>('clipboard_history', { search }) : [],
  reveal: (id: string) => invoke<Revealed>('clipboard_reveal', { id }),
  copy: (id: string) => invoke<void>('clipboard_copy', { id }),
  pin: (id: string, pinned: boolean) => invoke<void>('clipboard_pin', { id, pinned }),
  forget: (id: string) => invoke<void>('clipboard_forget', { id }),
  clear: () => invoke<void>('clipboard_clear', { confirmed: true }),
};

export function clipboardError(cause: unknown) {
  return typeof cause === 'string' && cause ? cause : 'A área de transferência não respondeu. Tente de novo.';
}
