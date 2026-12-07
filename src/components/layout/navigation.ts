import type { IconName } from './Icon';

type NavigationGroup = {
  label: string;
  items: readonly { id: string; label: string; icon: IconName }[];
};

export const navigation = {
  main: {
    label: 'Principal',
    items: [
      { id: 'overview', label: 'Visão Geral', icon: 'overview' },
      { id: 'devices', label: 'Dispositivos', icon: 'devices' },
    ],
  },
  tools: {
    label: 'Ferramentas',
    items: [
      { id: 'games', label: 'Biblioteca', icon: 'games' },
      { id: 'automations', label: 'Automações', icon: 'automations' },
    ],
  },
  support: {
    label: 'Ajuda e preferências',
    items: [
      { id: 'guides', label: 'Tutoriais', icon: 'guides' },
      { id: 'settings', label: 'Configurações', icon: 'settings' },
    ],
  },
} as const satisfies Record<string, NavigationGroup>;

type Group = typeof navigation[keyof typeof navigation];
export type PanelView = Group['items'][number]['id'];

export function viewTitle(view: PanelView) {
  return [...navigation.main.items, ...navigation.tools.items, ...navigation.support.items]
    .find(item => item.id === view)?.label;
}
