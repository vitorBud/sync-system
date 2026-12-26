import type { IconName } from './Icon';

/** `group` abre um grupo no menu lateral. A ordem é a mesma da navegação por teclado. */
export const navigation = [
  { id: 'overview', label: 'Visão Geral', icon: 'overview' },
  { id: 'devices', label: 'Dispositivos', icon: 'devices', group: 'Entre computadores' },
  { id: 'clipboard', label: 'Área de transferência', icon: 'clipboard' },
  { id: 'workspace', label: 'Workspace', icon: 'workspace' },
  { id: 'memory', label: 'Memória', icon: 'memory', group: 'Neste computador' },
  { id: 'storage', label: 'Armazenamento', icon: 'storage' },
  { id: 'games', label: 'Biblioteca de jogos', icon: 'games' },
  { id: 'automations', label: 'Automações', icon: 'automations' },
  { id: 'guides', label: 'Tutoriais', icon: 'guides', group: 'SYNC' },
  { id: 'settings', label: 'Configurações', icon: 'settings' },
] as const satisfies readonly { id: string; label: string; icon: IconName; group?: string }[];

export type PanelView = typeof navigation[number]['id'];

export function viewTitle(view: PanelView) {
  return navigation.find(item => item.id === view)?.label;
}
