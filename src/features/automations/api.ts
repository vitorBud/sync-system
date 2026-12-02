import { invoke } from '@tauri-apps/api/core';
import { native } from '../../platform/window';

export type Trigger =
  | { type: 'manual' }
  | { type: 'app_startup' }
  | { type: 'schedule'; hour: number; minute: number }
  | { type: 'game_started'; process_name: string }
  | { type: 'game_stopped'; process_name: string }
  | { type: 'sunshine_busy' }
  | { type: 'sunshine_free' };

export type AutomationStep =
  | { type: 'set_led'; on: boolean }
  | { type: 'wake_ps5' }
  | { type: 'open_remote_play' }
  | { type: 'wake_gamer_pc' }
  | { type: 'open_sunshine_panel' }
  | { type: 'launch_game'; game_id: string }
  | { type: 'set_focus_mode'; enabled: boolean }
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

export async function readAutomationLogs(): Promise<AutomationLogEntry[]> {
  return native ? invoke<AutomationLogEntry[]>('automation_logs') : [];
}

export async function runAutomationRule(ruleId: string, confirmed?: boolean): Promise<AutomationLogEntry> {
  if (!native) throw new Error('Disponível apenas no aplicativo desktop.');
  return invoke<AutomationLogEntry>('run_automation_rule', { ruleId, confirmed });
}
