export type DeviceId = 'local_pc' | 'gamer_wake';
export type ActionId = 'wake' | 'shutdown';
export interface Capability {
  actionId: ActionId;
  enabled: boolean;
  reason: string | null;
  confirmationRequired: boolean;
}
export interface Device {
  id: DeviceId;
  name: string;
  status: string;
  detail: string;
  capabilities: Capability[];
}
export interface Catalog { devices: Device[]; checkedAt: number }
export interface WakeTarget { mac: string; broadcast: string }
export interface Settings {
  version: 1;
  wakeTarget: WakeTarget | null;
}
export interface ActionRequest { deviceId: DeviceId; actionId: ActionId; confirmed?: boolean }
export interface ActionResult { message: string }
export interface ControlTransport {
  readCatalog(): Promise<Catalog>;
  readSettings(): Promise<Settings>;
  saveSettings(settings: Settings): Promise<void>;
  execute(request: ActionRequest): Promise<ActionResult>;
}
