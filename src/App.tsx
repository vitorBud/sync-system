import { useEffect, useState, type FormEvent } from 'react';
import { Sidebar } from './components/layout/Sidebar';
import { TopBar } from './components/layout/TopBar';
import { viewTitle, type PanelView } from './components/layout/navigation';
import { Controls } from './features/controls/Controls';
import { Games } from './features/games/Games';
import { Automations } from './features/automations/Automations';
import { Guides, type GuideTopic } from './features/guides/Guides';
import { Overview } from './features/overview/Overview';
import { Settings } from './features/settings/Settings';
import { native } from './platform/window';

const sidebarKey = 'sync.sidebar.collapsed';

function readSidebarPreference() {
  try {
    const saved = localStorage.getItem(sidebarKey);
    if (saved === 'true' || saved === 'false') return saved === 'true';
  } catch { /* Use the initial layout when storage is unavailable. */ }
  return window.matchMedia('(max-width: 640px)').matches;
}

export function App() {
  const [view, setView] = useState<PanelView>('overview');
  const [sidebarCollapsed, setSidebarCollapsed] = useState(readSidebarPreference);
  const [addingComputer, setAddingComputer] = useState(false);
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('remote');
  const [searchQuery, setSearchQuery] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    document.documentElement.dataset.runtime = native ? 'native' : 'browser';
  }, []);

  function toggleSidebar() {
    const collapsed = !sidebarCollapsed;
    setSidebarCollapsed(collapsed);
    try {
      localStorage.setItem(sidebarKey, String(collapsed));
    } catch { /* Keep the preference for the current session. */ }
  }

  function navigate(tab: PanelView) {
    setAddingComputer(false);
    setSearchQuery('');
    setView(tab);
  }

  function openGuide(topic: GuideTopic) {
    setGuideTopic(topic);
    navigate('guides');
  }

  function handleSearchSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const query = searchQuery.trim().toLowerCase();
    if (!query) return;
    if (/rustdesk|acesso remoto|conectar computadores|sincronizar/.test(query)) {
      openGuide('remote');
    } else if (/wake.on.lan|despertar|acordar/.test(query)) {
      openGuide('wol');
    } else {
      setView('games');
    }
  }

  return <div className="app-window" data-sidebar={sidebarCollapsed ? 'collapsed' : 'expanded'}>
    <Sidebar collapsed={sidebarCollapsed} view={view} onToggle={toggleSidebar} onNavigate={navigate} />
    <div className="app-workspace">
      <TopBar title={viewTitle(view)} showSearch={view !== 'games'} query={searchQuery}
        onQueryChange={setSearchQuery} onSearch={handleSearchSubmit} onError={setError} />
      <main className="app-content" key={view}>
        {error && <p className="control-feedback" role="alert">{error}</p>}
        {view === 'overview' && <Overview onNavigate={navigate} onOpenGuide={openGuide}
          onAddComputer={() => { navigate('devices'); setAddingComputer(true); }} />}
        {view === 'devices' && <Controls onOpenGuide={openGuide} addingComputer={addingComputer} />}
        {view === 'games' && <Games initialQuery={searchQuery} onOpenGuide={() => openGuide('games')} />}
        {view === 'automations' && <Automations />}
        {view === 'guides' && <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={navigate} />}
        {view === 'settings' && <Settings sidebarCollapsed={sidebarCollapsed} onToggleSidebar={toggleSidebar} />}
      </main>
      {!native && <footer className="preview-label">Prévia do aplicativo</footer>}
    </div>
  </div>;
}
