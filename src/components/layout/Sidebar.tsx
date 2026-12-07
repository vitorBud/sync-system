import { Icon } from './Icon';
import { navigation, type PanelView } from './navigation';
import { AppUpdates } from '../../features/updates/AppUpdates';

const syncLogo = new URL('../../../src-tauri/icons/sync-system.png', import.meta.url).href;

export function Sidebar({ collapsed, view, onToggle, onNavigate }: {
  collapsed: boolean;
  view: PanelView;
  onToggle: () => void;
  onNavigate: (view: PanelView) => void;
}) {
  const toggleLabel = collapsed ? 'Expandir barra lateral' : 'Recolher barra lateral';

  return <aside className="sidebar" aria-label="Barra lateral">
    <div className="sidebar-header">
      <button className="sidebar-brand" type="button" aria-label="Ir para Visão Geral"
        data-tooltip={collapsed ? 'Visão Geral' : undefined} onClick={() => onNavigate('overview')}>
        <img className="sidebar-logo" src={syncLogo} alt="" draggable={false} />
        <span className="sidebar-label">SYNC</span>
      </button>
      <button className="icon-button sidebar-toggle" type="button" aria-label={toggleLabel}
        aria-expanded={!collapsed} aria-controls="sync-navigation" data-tooltip={toggleLabel} onClick={onToggle}>
        <Icon name="sidebar" />
      </button>
    </div>

    <nav className="sidebar-nav" id="sync-navigation" aria-label="Navegação principal">
      {Object.entries(navigation).map(([key, group]) => (
        <div className={`sidebar-group sidebar-group-${key}`} key={key} role="group" aria-label={group.label}>
          {key !== 'support' && <span className="sidebar-group-label sidebar-label" aria-hidden="true">{group.label}</span>}
          {group.items.map(item => (
            <button className="sidebar-item" key={item.id} type="button" aria-current={view === item.id ? 'page' : undefined}
              aria-label={item.label} data-tooltip={collapsed ? item.label : undefined} onClick={() => onNavigate(item.id)}>
              <Icon name={item.icon} />
              <span className="sidebar-label">{item.label}</span>
            </button>
          ))}
        </div>
      ))}
    </nav>
    <AppUpdates collapsed={collapsed} />
  </aside>;
}
