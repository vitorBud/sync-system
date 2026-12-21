import type { CSSProperties } from 'react';
import { Icon } from './Icon';
import { navigation, type PanelView } from './navigation';

export function NavigationDock({ view, onNavigate, updateAvailable, pending = 0 }: {
  view: PanelView;
  onNavigate: (view: PanelView) => void;
  updateAvailable: boolean;
  /** Ações do Connect que esperam resposta neste computador. */
  pending?: number;
}) {
  const selection = {
    '--dock-count': navigation.length, '--dock-index': navigation.findIndex(item => item.id === view),
  } as CSSProperties;
  return <nav className="navigation-dock glass-surface" aria-label="Navegação principal" style={selection}>
    <span className="dock-selection" aria-hidden="true" />
    <span className="dock-glint" key={view} aria-hidden="true" />
    {navigation.map(item => (
      <button key={item.id} type="button" className="dock-item" aria-label={item.label}
        aria-current={view === item.id ? 'page' : undefined} data-tooltip={item.label}
        aria-description={item.id === 'settings' && updateAvailable ? 'Atualização disponível'
          : item.id === 'devices' && pending ? (pending === 1 ? '1 ação aguardando você' : `${pending} ações aguardando você`) : undefined}
        onClick={() => onNavigate(item.id)}>
        <Icon name={item.icon} />
        {item.id === 'settings' && updateAvailable && <span className="dock-update" aria-hidden="true" />}
        {item.id === 'devices' && pending > 0 && <span className="dock-update dock-pending" aria-hidden="true" />}
      </button>
    ))}
  </nav>;
}
