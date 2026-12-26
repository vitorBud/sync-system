import { Channel } from '@tauri-apps/api/core';
import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';

export type Permission = { view: boolean; control: boolean; audio: boolean };
export type Ending = 'viewer' | 'local' | 'revoked' | 'dropped' | 'locked' | 'captureFailed' | 'closed' | 'protocol';
export type RemotePeer = {
  fingerprint: string; permission: Permission; unattended: boolean; unattendedUntilUtcMs: number | null;
  responding: boolean;
  /** `null` enquanto o outro computador não disse o que sabe fazer. */
  supported: boolean | null;
  acceptsPassword: boolean | null;
  /** Senhas erradas desde a última certa, contadas neste computador. */
  passwordFailures: number; passwordPausedUntilUtcMs: number | null;
};
/** O serviço do Windows que mostra a tela de login e os avisos do sistema. */
export type GuardState = {
  installed: boolean; responding: boolean; outdated: boolean;
  /** `current` falso: o serviço permite menos do que o SYNC permite agora. */
  peers: { fingerprint: string; current: boolean }[];
};
export type RemoteRequest = { id: string; fingerprint: string; name: string; control: boolean; audio: boolean; expiresAtUtcMs: number };
export type ActiveSession = {
  fingerprint: string; name: string; control: boolean; audio: boolean; unattended: boolean; startedAtUtcMs: number;
};
export type SessionRecord = {
  id: string; fingerprint: string; name: string; control: boolean; audio: boolean; unattended: boolean;
  startedAtUtcMs: number; endedAtUtcMs: number | null; ending: Ending | null;
};
export type Overview = {
  native: { supported: boolean; screen: boolean; input: boolean };
  experimental: boolean; request: RemoteRequest | null; active: ActiveSession | null; stopLetter: string | null;
  viewing: boolean; peers: RemotePeer[]; sessions: SessionRecord[];
  /** `null` onde o SYNC não alcança a tela de login. */
  guard: GuardState | null;
};
export type Platform = 'macos' | 'windows' | 'other';
export type Answer =
  | { result: 'started'; session: string; control: boolean; audio: boolean; inputBlocked: boolean; platform: Platform }
  | { result: 'wrongPassword'; left: number }
  | { result: 'passwordPaused'; minutes: number }
  | { result: 'passwordOff' | 'notAllowed' | 'declined' | 'expired' | 'busy' | 'locked' | 'needsScreenPermission' | 'unsupported' | 'unsafe' };
export type Display = { id: number; width: number; height: number; primary: boolean };
export type Quality = { auto: boolean; height: 0 | 720 | 1080 | 1440; fps: 30 | 60 };
export type MouseButton = 'left' | 'right' | 'middle' | 'back' | 'forward';
export type Gesture =
  | { do: 'move'; x: number; y: number }
  | { do: 'button'; button: MouseButton; down: boolean }
  | { do: 'wheel'; x: number; y: number }
  | { do: 'key'; code: string; down: boolean }
  | { do: 'text'; text: string };
export type Message =
  | { type: 'gesture'; gesture: Gesture }
  | { type: 'display'; id: number }
  | { type: 'quality'; quality: Quality }
  | { type: 'refresh' };
/** Avisos que chegam junto com a imagem. */
export type Notice =
  | { type: 'displays'; displays: Display[]; current: number }
  | { type: 'pace'; height: number; kbps: number }
  | { type: 'latency'; ms: number }
  | { type: 'controlOff' | 'reconnecting' }
  | { type: 'resumed'; control: boolean; audio: boolean }
  | { type: 'ended'; end: Ending };
export type UnattendedChoice = { kind: 'off' } | { kind: 'always'; password: string } | { kind: 'for'; hours: number; password: string };

export const remoteApi = {
  overview: async () => native ? invoke<Overview>('remote_overview') : undefined,
  allow: (fingerprint: string, permission: Permission) => invoke<Overview>('remote_allow', { fingerprint, permission }),
  unattended: (fingerprint: string, choice: UnattendedChoice) => invoke<Overview>('remote_unattended', { fingerprint, choice }),
  /** Ligar abre o pedido de administrador do Windows e só termina quando o serviço confirma. */
  guard: (fingerprint: string, on: boolean) => invoke<Overview>('remote_guard', { fingerprint, on }),
  decide: (id: string, choice: 'refuse' | 'view' | 'accept') => invoke<Overview>('remote_decide', { id, choice }),
  askSystem: (permission: 'screen' | 'input') => invoke<Overview>('remote_ask_system', { permission }),
  stop: () => invoke<void>('remote_stop'),
  /** Com senha, o outro computador responde sozinho. Sem ela, só termina quando alguém responde lá.
      A imagem chega por `onPacket`. */
  open: (fingerprint: string, control: boolean, audio: boolean, password: string, onPacket: (packet: ArrayBuffer) => void) => {
    const screen = new Channel<ArrayBuffer>();
    screen.onmessage = packet => { if (packet instanceof ArrayBuffer) onPacket(packet); };
    return invoke<Answer>('remote_open', { fingerprint, control, audio, password: password || null, screen });
  },
  send: (messages: Message[], seen: number) => invoke<void>('remote_send', { messages, seen }),
  close: () => invoke<void>('remote_close'),
  fullscreen: (on: boolean) => invoke<void>('remote_fullscreen', { on }),
};

export function remoteError(cause: unknown) {
  return typeof cause === 'string' && cause ? cause : 'O acesso remoto não respondeu. Tente de novo.';
}
