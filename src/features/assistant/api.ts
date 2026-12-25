import { invoke } from '@tauri-apps/api/core';

/** O principal é a conta da pessoa no ChatGPT. O Ollama só responde numa emergência pedida por ela. */
export type ProviderId = 'chatgpt' | 'ollama';
export type Category = 'devices' | 'files' | 'projects' | 'activity' | 'games' | 'transfers' | 'storage';

export type Chatgpt = {
  signedIn: boolean; known: boolean; email: string | null; model: string | null;
  consent: Category[] | null; consentAtUtcMs: number | null; retention: string;
};
export type Card = { title: string; target: string; effect: string; details: string[] };
export type Live = {
  conversation: string; text: string; tool: string | null;
  proposal: { id: string; card: Card; expiresInMs: number } | null;
};
export type Status = {
  tokenLimit: number; chatgpt: Chatgpt;
  /** Modelo do Ollama para emergências. */
  emergency: string | null;
  signingIn: boolean; live: Live | null;
};
export type Model = { id: string; name: string; tools: boolean | null; bytes: number | null; heavy: boolean };

export type Usage = { input: number; output: number };
export type Conversation = {
  id: string; title: string; provider: ProviderId; model: string; hasTools: boolean;
  updatedAtUtcMs: number; usage: Usage; tokenLimit: number;
};

export type Target =
  | { kind: 'device'; registered: string | null; fingerprint: string | null }
  | { kind: 'indexedFile' | 'recordedFile' | 'game'; id: string }
  | { kind: 'sharedFile'; owner: string; id: string; revision: number }
  | { kind: 'project' | 'item'; id: string; owner: string | null };
/** Escrita pelo Rust, e não pelo modelo. `computer` vazio é este computador. */
export type Source = {
  name: string; title: string; computer: string | null;
  /** O nome do computador foi anunciado por ele, sem revisão local. */
  announced: boolean;
  atUtcMs: number | null; copiedAtUtcMs: number | null; live: boolean; target: Target;
};
export type Decided = {
  card: Card; decision: 'approved' | 'declined' | 'expired' | 'cancelled'; failed: boolean; message: string | null;
};
export type ToolResult = {
  callId: string; tool: string; content: string; error: boolean; categories: Category[];
  sources: Source[]; decided: Decided | null;
};
export type Problem = 'cancelled' | 'signedOut' | 'vaultLocked' | 'notEligible' | 'network' | 'planLimit' | 'rateLimited' | 'overloaded'
  | 'modelMissing' | 'tooLong' | 'lengthLimit' | 'refused' | 'tokenLimit' | 'tooManySteps' | 'noConsent'
  | 'consentChanged' | 'localUnavailable' | 'failed';
export type Body =
  | { role: 'user'; text: string }
  | { role: 'assistant'; text: string; calls: { id: string; name: string }[]; problem: Problem | null; usage: Usage }
  | { role: 'tools'; results: ToolResult[] };
export type Message = { id: number; atUtcMs: number; body: Body };
export type Opened = { conversation: Conversation; messages: Message[]; live: Live | null };

/** Minutos a leste de UTC, para o Rust entender "ontem" e "esta semana". */
const offsetMinutes = () => -new Date().getTimezoneOffset();

export const assistantApi = {
  status: () => invoke<Status>('assistant_status'),
  conversations: (term: string) => invoke<Conversation[]>('assistant_conversations', { term }),
  read: (id: string) => invoke<Opened>('assistant_read', { id }),
  send: (conversation: string | null, text: string, emergency = false) =>
    invoke<string>('assistant_send', { conversation, text, offsetMinutes: offsetMinutes(), emergency }),
  retry: (id: string) => invoke<void>('assistant_retry', { id }),
  cancel: () => invoke<void>('assistant_cancel'),
  decide: (proposal: string, approved: boolean) => invoke<void>('assistant_decide', { proposal, approved }),
  rename: (id: string, name: string) => invoke<void>('assistant_rename', { id, name }),
  remove: (id: string | null) => invoke<void>('assistant_delete', { id }),
  raiseLimit: (id: string) => invoke<void>('assistant_raise_limit', { id }),
  blocked: (id: string) => invoke<Problem | null>('assistant_blocked', { id }),
  models: (provider: ProviderId) => invoke<Model[]>('assistant_models', { provider }),
  setModel: (provider: ProviderId, model: string) => invoke<Status>('assistant_set_model', { provider, model }),
  setLimit: (tokenLimit: number) => invoke<Status>('assistant_set_limit', { tokenLimit }),
  signIn: (other: boolean) => invoke<Status>('assistant_sign_in', { other }),
  cancelSignIn: () => invoke<void>('assistant_cancel_sign_in'),
  signOut: () => invoke<boolean>('assistant_sign_out'),
  openUsage: () => invoke<void>('assistant_open_usage'),
  consent: (categories: Category[] | null) => invoke<Status>('assistant_consent', { categories }),
  preview: (category: Category, categories: Category[]) =>
    invoke<string>('assistant_preview', { category, categories, offsetMinutes: offsetMinutes() }),
};

export const errorText = (cause: unknown) =>
  typeof cause === 'string' ? cause : 'O Assistente não respondeu. Feche e abra o SYNC se isso continuar.';
