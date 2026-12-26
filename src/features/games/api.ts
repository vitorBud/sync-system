import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';

export type GameSource = 'steam' | 'epic' | 'xbox' | 'gog' | 'ubisoft' | 'ea' | 'battle_net' | 'application' | 'folder' | 'manual' | 'other';
export type GameCover =
  | { kind: 'image'; url: string }
  | { kind: 'epic'; title: string; namespace: string };
export type Copy = {
  id: string; name: string; source: GameSource; sizeBytes: number | null;
  /** Vazio quando quem informou o espaço foi a plataforma. */
  sizeMeasuredAtUtcMs: number | null;
  measurable: boolean; apart: boolean; running: boolean;
};
export type Elsewhere = { fingerprint: string; source: GameSource; sizeBytes: number | null };
/** O que o SYNC observou neste computador. */
export type Measured = { seconds: number; sessions: number; lastAtUtcMs: number };
/** O que a conta Steam informou. `achievements` é zero quando o jogo não tem e `null` quando falta consultar. */
export type SteamGame = { minutes: number; lastPlayedUtcMs: number | null; achieved: number | null; achievements: number | null };
export type Activity = { atUtcMs: number; from: 'steam' | 'measured' | 'opened' };
export type Title = {
  key: string; name: string; favorite: boolean; cover: GameCover | null; copies: Copy[]; elsewhere: Elsewhere[];
  collections: string[]; sizeBytes: number | null; measured: Measured | null; steam: SteamGame | null; lastActivity: Activity | null;
};
export type Shelf = { source: GameSource; games: number; unread: number; failed: boolean };
export type Collection = { id: string; name: string };
export type Totals = {
  here: number; sizeBytes: number; unsizedCopies: number; bySource: Partial<Record<GameSource, number>>;
  measuredSeconds: number; measuredWeekSeconds: number; steamMinutes: number | null; steamGames: number;
};
export type Library = {
  titles: Title[]; shelves: Shelf[]; scanFolders: string[]; collections: Collection[];
  computers: { fingerprint: string; readAtUtcMs: number; partial: boolean; games: number }[];
  totals: Totals; measuringSinceUtcMs: number | null; steam: { account: string; readAtUtcMs: number | null } | null;
  recordsUnavailable: boolean; readAtUtcMs: number;
};
export type GamesPeer = { fingerprint: string; name: string; allowed: boolean; responding: boolean; supported: boolean | null };
export type Phase = 'checking' | 'waking' | 'waiting' | 'ready' | 'silent' | 'unwakeable' | 'cancelled';
export type Trip = {
  id: string; fingerprint: string; phase: Phase; via: 'local' | 'bridge' | null; wokenAtUtcMs: number | null;
  answeredAtUtcMs: number | null; deadlineUtcMs: number | null; message: string | null;
};

const call = <T>(command: string, args?: Record<string, unknown>) =>
  native ? invoke<T>(command, args) : Promise.reject(new Error('Disponível apenas no aplicativo desktop.'));

export const gamesApi = {
  /** `fresh` lê as plataformas de novo. */
  library: (fresh = false) => call<Library>('games_library', { fresh }),
  launch: (gameId: string) => call<string>('launch_game', { gameId }),
  favorite: (title: string, on: boolean) => call<void>('games_favorite', { title, on }),
  /** Abre o seletor do sistema. Falso quando a pessoa desiste. */
  addFolder: () => call<boolean>('games_add_folder'),
  removeFolder: (folder: string) => call<void>('games_remove_folder', { folder }),
  addGame: (name: string, args: string) => call<boolean>('games_add_game', { name, args }),
  removeGame: (id: string) => call<void>('games_remove_game', { id }),
  setApart: (id: string, apart: boolean) => call<void>('games_set_apart', { id, apart }),
  measureSize: (id: string) => call<number>('games_measure_size', { id }),
  saveCollection: (id: string | null, name: string) => call<string>('games_save_collection', { id, name }),
  removeCollection: (id: string) => call<void>('games_remove_collection', { id }),
  collect: (collection: string, title: string, on: boolean) => call<void>('games_collect', { collection, title, on }),
  setMeasuring: (on: boolean) => call<void>('games_set_measuring', { on }),
  clearMeasured: () => call<void>('games_clear_measured'),
  connectSteam: (key: string, account: string, consent: boolean) => call<void>('games_steam_connect', { key, account, consent }),
  /** Quantos jogos ainda faltam para as conquistas. */
  refreshSteam: () => call<number>('games_steam_refresh'),
  disconnectSteam: () => call<void>('games_steam_disconnect'),
  steamKeyPage: () => call<void>('games_steam_key_page'),
  peers: () => call<GamesPeer[]>('games_peers'),
  allow: (fingerprint: string, allowed: boolean) => call<void>('games_allow', { fingerprint, allowed }),
  /** Falso quando o outro computador não permite. */
  askPeer: (fingerprint: string) => call<boolean>('games_ask_peer', { fingerprint }),
  playThere: (fingerprint: string) => call<Trip>('games_play_there', { fingerprint }),
  trip: () => call<Trip | null>('games_trip'),
  endTrip: () => call<void>('games_end_trip'),
};

/** Só o que as automações precisam para escolher um jogo. */
export const readGamesCatalog = async () =>
  native ? invoke<{ id: string; name: string; processName: string | null }[]>('games_catalog') : [];

export const gamesError = (cause: unknown) => typeof cause === 'string' && cause.includes(' ') ? cause
  : cause instanceof Error ? cause.message : 'Não foi possível concluir. Tente de novo.';

const epicCovers = new Map<string, Promise<string | null>>();

export function readEpicGameCover(title: string, namespace: string) {
  const key = JSON.stringify([namespace, title]);
  let pending = epicCovers.get(key);
  if (!pending) {
    pending = invoke<string | null>('epic_game_cover', { title, namespace })
      .catch(() => null)
      .then(url => {
        if (!url) epicCovers.delete(key);
        return url;
      });
    epicCovers.set(key, pending);
  }
  return pending;
}
