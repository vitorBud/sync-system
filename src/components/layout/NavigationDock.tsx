import type { CSSProperties } from 'react';
import { Icon } from './Icon';
import { navigation, type PanelView } from './navigation';

export function NavigationDock({ view, onNavigate, updateAvailable }: {
  view: PanelView;
  onNavigate: (view: PanelView) => void;
  updateAvailable: boolean;
}) {
  const selection = {
    '--dock-count': navigation.length, '--dock-index': navigation.findIndex(item => item.id === view),
  } as CSSProperties;
  return <nav className="navigation-dock glass-surface" aria-label="Navegação principal" style={selection}>
    <span className="dock-selection" aria-hidden="true" />
    {navigation.map(item => (
      <button key={item.id} type="button" className="dock-item" aria-label={item.label}
        aria-current={view === item.id ? 'page' : undefined} data-tooltip={item.label}
        aria-description={item.id === 'settings' && updateAvailable ? 'Atualização disponível' : undefined}
        onClick={() => onNavigate(item.id)}>
        <Icon name={item.icon} />
        {item.id === 'settings' && updateAvailable && <span className="dock-update" aria-hidden="true" />}
      </button>
    ))}
  </nav>;
}
