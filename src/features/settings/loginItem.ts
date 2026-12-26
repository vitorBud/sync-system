import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';

/** Início com o sistema. O estado vem do Windows (registro do usuário) ou do macOS
 * (LaunchAgent), e não de um arquivo do SYNC. */
export type LoginItemStatus = { supported: boolean; enabled: boolean };

export async function loginItemStatus(): Promise<LoginItemStatus> {
  if (!native) return { supported: false, enabled: false };
  return invoke<LoginItemStatus>('login_item_status');
}

export async function setLoginItem(enabled: boolean): Promise<LoginItemStatus> {
  return invoke<LoginItemStatus>('set_login_item', { enabled });
}
