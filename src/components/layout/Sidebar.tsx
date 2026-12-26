import { Fragment, type CSSProperties } from 'react';
import { macTitlebar } from '../../platform/window';
import { Icon } from './Icon';
import { SyncMark } from './SyncMark';
import { navigation, type PanelView } from './navigation';

export function Sidebar({ view, onNavigate, onOpenCommands, updateAvailable, pending = 0 }: {
  view: PanelView;
  onNavigate: (view: PanelView) => void;
  onOpenCommands: () => void;
  updateAvailable: boolean;
  /** Ações do Connect que esperam resposta neste computador. */
  pending?: number;
}) {
  const index = navigation.findIndex(item => item.id === view);
  const position = {
    '--nav-index': index, '--nav-groups': navigation.slice(0, index + 1).filter(item => 'group' in item).length,
  } as CSSProperties;
  return <aside className="sidebar" aria-label="Barra lateral">
    <div className="sidebar-brand">
      <SyncMark size={26} />
      <span>SYNC</span>
    </div>
    <button className="sidebar-commands ui-button" type="button" onClick={onOpenCommands}
      aria-label="Comandos" aria-keyshortcuts={macTitlebar ? 'Meta+K' : 'Control+K'} title="Central de comandos">
      <Icon name="search" /><span>Comandos</span><kbd aria-hidden="true">{macTitlebar ? '⌘K' : 'Ctrl K'}</kbd>
    </button>
    <nav className="sidebar-nav" aria-label="Navegação principal" style={position}>
      <span className="sidebar-selection" aria-hidden="true" />
      {navigation.map(item => <Fragment key={item.id}>
        {'group' in item && <span className="sidebar-group" aria-hidden="true"><span>{item.group}</span></span>}
        <button type="button" className="sidebar-item" aria-label={item.label}
          aria-current={view === item.id ? 'page' : undefined} data-tooltip={item.label}
          aria-description={item.id === 'settings' && updateAvailable ? 'Atualização disponível'
            : item.id === 'devices' && pending ? (pending === 1 ? '1 ação aguardando você' : `${pending} ações aguardando você`) : undefined}
          onClick={() => onNavigate(item.id)}>
          <Icon name={item.icon} />
          <span className="sidebar-label">{item.label}</span>
          {item.id === 'settings' && updateAvailable && <span className="sidebar-mark" aria-hidden="true" />}
          {item.id === 'devices' && pending > 0 && <span className="sidebar-mark sidebar-pending" aria-hidden="true">{pending}</span>}
        </button>
      </Fragment>)}
    </nav>
  </aside>;
}
