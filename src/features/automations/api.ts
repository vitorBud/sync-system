import { invoke } from '@tauri-apps/api/core';
import { native } from '../../platform/window';

export type Trigger =
  | { type: 'manual' }
  | { type: 'app_startup' }
  | { type: 'schedule'; hour: number; minute: number }
  | { type: 'game_started'; process_name: string }
  | { type: 'game_stopped'; process_name: string };

export type AutomationStep =
  | { type: 'wake_gamer_pc' }
  | { type: 'launch_game'; game_id: string }
  | { type: 'delay'; seconds: number }
  | { type: 'shutdown_local_pc' };

export interface AutomationRule {
  id: string;
  name: string;
  enabled: boolean;
  trigger: Trigger;
  steps: AutomationStep[];
}

export interface AutomationConfig {
  version: 1;
  enabled: boolean;
  launchOnStartup: boolean;
  pollIntervalSecs: number;
  confirmDestructive: boolean;
  rules: AutomationRule[];
}

export interface AutomationLogEntry {
  timestamp: number;
  ruleId: string;
  ruleName: string;
  triggerLabel: string;
  success: boolean;
  summary: string;
}

const previewConfig: AutomationConfig = {
  version: 1,
  enabled: true,
  launchOnStartup: false,
  pollIntervalSecs: 15,
  confirmDestructive: true,
  rules: [],
};

export async function readAutomationConfig(): Promise<AutomationConfig> {
  return native ? invoke<AutomationConfig>('automation_config') : previewConfig;
}

export async function saveAutomationConfig(config: AutomationConfig): Promise<void> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  await invoke('save_automation_config', { config });
}

/** Regra de outra versão do SYNC. Fica guardada e desativada, e só sai a pedido do usuário. */
export interface PreservedRule { id: string; name: string }

export async function readPreservedRules(): Promise<PreservedRule[]> {
  return native ? invoke<PreservedRule[]>('preserved_automation_rules') : [];
}

export async function discardPreservedRule(id: string): Promise<PreservedRule[]> {
  return invoke<PreservedRule[]>('discard_preserved_rule', { id, confirmed: true });
}

export async function readAutomationLogs(): Promise<AutomationLogEntry[]> {
  return native ? invoke<AutomationLogEntry[]>('automation_logs') : [];
}

export async function runAutomationRule(ruleId: string, confirmed?: boolean): Promise<AutomationLogEntry> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  return invoke<AutomationLogEntry>('run_automation_rule', { ruleId, confirmed });
}
