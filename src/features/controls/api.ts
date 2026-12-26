import { invoke } from '../../platform/invoke.ts';

export { controlTransport } from '../../platform/controlTransport';
export type { Catalog, Device, ActionRequest, Settings } from '../../core/devices';

export type DeviceKind = 'windows-desktop' | 'windows-notebook' | 'mac';
export type RemoteComputer = {
  deviceId: string;
  name: string;
  rustdeskId: string | null;
  kind: DeviceKind | null;
  systemName: string | null;
  connectFingerprint: string | null;
};

export type RemoteDraft = Omit<RemoteComputer, 'deviceId' | 'systemName'> & { deviceId: string | null };

export type RemoteState = {
  settings: { computers: RemoteComputer[] };
  clientInstalled: boolean;
  localId: string | null;
};

export function readRemoteComputers() {
  return invoke<RemoteState>('remote_computers');
}

export function probeLocalRustDesk() {
  return invoke<string | null>('probe_local_rustdesk');
}

export function connectRemoteComputer(deviceId: string) {
  return invoke<void>('connect_remote_computer', { deviceId });
}

export function saveRemoteComputer(draft: RemoteDraft) {
  return invoke<RemoteState['settings']>('save_remote_computer', { draft });
}

export function relinkRemoteComputer(deviceId: string, fingerprint: string) {
  return invoke<RemoteState['settings']>('relink_remote_computer', { deviceId, fingerprint });
}

export function removeRemoteComputer(deviceId: string) {
  return invoke<RemoteState['settings']>('remove_remote_computer', { deviceId });
}
