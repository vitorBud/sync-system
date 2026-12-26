import type { IconName } from './Icon';

export const navigation = [
  { id: 'overview', label: 'Visão Geral', icon: 'overview' },
  { id: 'devices', label: 'Dispositivos', icon: 'devices' },
  { id: 'clipboard', label: 'Área de transferência', icon: 'clipboard' },
  { id: 'memory', label: 'Memória', icon: 'memory' },
  { id: 'storage', label: 'Armazenamento', icon: 'storage' },
  { id: 'games', label: 'Biblioteca de jogos', icon: 'games' },
  { id: 'automations', label: 'Automações', icon: 'automations' },
  { id: 'guides', label: 'Tutoriais', icon: 'guides' },
  { id: 'settings', label: 'Configurações', icon: 'settings' },
] as const satisfies readonly { id: string; label: string; icon: IconName }[];

export type PanelView = typeof navigation[number]['id'];

export function viewTitle(view: PanelView) {
  return navigation.find(item => item.id === view)?.label;
}
