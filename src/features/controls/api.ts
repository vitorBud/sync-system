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
