import { invoke } from '@tauri-apps/api/core';

export { controlTransport } from '../../platform/controlTransport';
export type { Catalog, Device, ActionRequest, Settings } from '../../core/devices';

export type RemoteComputer = { id: string; name: string };

export type RemoteState = {
  settings: { computers: RemoteComputer[] };
  clientInstalled: boolean;
  localId: string | null;
};

export function readRemoteComputers() {
  return invoke<RemoteState>('remote_computers');
}

export function connectRemoteComputer(id: string) {
  return invoke<void>('connect_remote_computer', { id });
}

export async function saveRemoteComputers(computers: RemoteComputer[]) {
  const settings = { computers };
  await invoke<void>('save_remote_computers', { settings });
  return settings;
}

export function removeRemoteComputer(computers: RemoteComputer[], id: string) {
  return saveRemoteComputers(computers.filter(computer => computer.id !== id));
}
