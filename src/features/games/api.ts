import { invoke } from '@tauri-apps/api/core';
import { native } from '../../platform/window';

export type GameSource = 'steam' | 'epic' | 'xbox' | 'folder' | 'manual';

type GameCover =
  | { kind: 'image'; url: string }
  | { kind: 'epic'; title: string; namespace: string };

export interface GameEntry {
  id: string;
  name: string;
  source: GameSource;
  favorite: boolean;
  processName: string | null;
  detail: string;
  cover?: GameCover | null;
}

export interface GamesCatalog {
  games: GameEntry[];
  scanFolders: string[];
  scannedAt: number;
}

const previewCatalog: GamesCatalog = {
  games: [],
  scanFolders: [],
  scannedAt: 0,
};

export async function readGamesCatalog(): Promise<GamesCatalog> {
  return native ? invoke<GamesCatalog>('games_catalog') : previewCatalog;
}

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

export async function launchGame(gameId: string): Promise<string> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  return invoke<string>('launch_game', { gameId });
}

export async function toggleGameFavorite(gameId: string): Promise<boolean> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  return invoke<boolean>('toggle_game_favorite', { gameId });
}

export async function addScanFolder(folder: string): Promise<void> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  await invoke('add_scan_folder', { folder });
}

export async function removeScanFolder(folder: string): Promise<void> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  await invoke('remove_scan_folder', { folder });
}

export async function addCustomGame(name: string, path: string, args?: string): Promise<void> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  await invoke('add_custom_game', { name, path, args });
}

export async function removeCustomGame(gameId: string): Promise<void> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  await invoke('remove_custom_game', { gameId });
}

export async function pickGameFile(): Promise<string | null> {
  if (!native) return null;
  return invoke<string | null>('pick_game_file');
}

export async function pickGameFolder(): Promise<string | null> {
  if (!native) return null;
  return invoke<string | null>('pick_game_folder');
}
