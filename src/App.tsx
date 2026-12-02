import { useEffect, useState, type FormEvent, type ReactNode } from 'react';
import { Controls } from './features/controls/Controls';
import { Games } from './features/games/Games';
import { Automations } from './features/automations/Automations';
import { Guides, type GuideTopic } from './features/guides/Guides';
import { Overview } from './features/overview/Overview';
import { AppUpdates } from './features/updates/AppUpdates';
import { closeWindow, dragWindow, minimizeWindow, native } from './platform/window';

const syncLogo = new URL('../src-tauri/icons/sync-system.png', import.meta.url).href;

type PanelView = 'overview' | 'devices' | 'games' | 'automations' | 'guides';

const railItems: { id: PanelView; label: string; icon: ReactNode }[] = [
  {
    id: 'overview',
    label: 'Visão Geral',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" />
        <path d="M10 21v-6h4v6" />
      </svg>
    ),
  },
  {
    id: 'devices',
    label: 'Dispositivos',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <rect x="3" y="3" width="7" height="7" rx="1.5" />
        <rect x="14" y="3" width="7" height="7" rx="1.5" />
        <rect x="3" y="14" width="7" height="7" rx="1.5" />
        <rect x="14" y="14" width="7" height="7" rx="1.5" />
      </svg>
    ),
  },
  {
    id: 'games',
    label: 'Biblioteca',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M6 12h4m-2-2v4m7-3h.01M18 13h.01" />
        <path d="M5.5 7.5h13a3.5 3.5 0 0 1 3.4 4.3l-.9 3.9A2.6 2.6 0 0 1 18.5 18c-1.2 0-2-.7-2.6-1.5l-.9-1.2h-6l-.9 1.2C7.5 17.3 6.7 18 5.5 18A2.6 2.6 0 0 1 3 15.7l-.9-3.9A3.5 3.5 0 0 1 5.5 7.5Z" />
      </svg>
    ),
  },
  {
    id: 'automations',
    label: 'Automações',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M13 2 4 14h7l-1 8 9-12h-7l1-8Z" />
      </svg>
    ),
  },
  {
    id: 'guides',
    label: 'Tutoriais',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" />
        <path d="M14 2v6h6M8 13h8M8 17h5" />
      </svg>
    ),
  },
];

export function App() {
  const [view, setView] = useState<PanelView>('overview');
  const [addingComputer, setAddingComputer] = useState(false);
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('remote');
  const [searchQuery, setSearchQuery] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    document.documentElement.dataset.runtime = native ? 'native' : 'browser';
  }, []);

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

  const activeTitle = railItems.find(item => item.id === view)?.label;

  return <main className="shell">
    <section className="dash-shell" aria-label="Sync System">
      <aside className="icon-rail">
        <button type="button" className="rail-logo" aria-label="Ir para Visão Geral" onClick={() => navigate('overview')}>
          <img className="sync-logo" src={syncLogo} alt="" draggable={false} />
        </button>
        <nav className="rail-nav" aria-label="Navegação principal">
          {railItems.map(item => (
            <button key={item.id} type="button" className={'rail-btn' + (view === item.id ? ' active' : '')}
              aria-label={item.label} title={item.label} aria-pressed={view === item.id}
              onClick={() => navigate(item.id)}>
              {item.icon}
            </button>
          ))}
        </nav>
      </aside>

      <div className="dash-body">
        <header className="dash-topbar">
          {native && <span className="grip" title="Arrastar janela" aria-hidden="true" onPointerDown={event => {
            if (event.button === 0) void dragWindow().catch(() => setError('Não foi possível mover a janela.'));
          }}>⠿</span>}
          <div className="top-context">
            <span className="context-title">Sync System</span>
            <span className="context-sep">·</span>
            <span className="context-sub">{activeTitle}</span>
          </div>

          {view !== 'games' && <form className="top-search" onSubmit={handleSearchSubmit}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
              <circle cx="11" cy="11" r="7" />
              <path d="m20 20-3.5-3.5" />
            </svg>
            <input type="search" aria-label="Buscar jogo ou guia" placeholder="Buscar jogo ou guia…"
              value={searchQuery} onChange={event => setSearchQuery(event.target.value)} />
          </form>}

          {native && <div className="top-actions">
            <button type="button" className="top-win-btn" title="Minimizar" aria-label="Minimizar"
              onClick={() => void minimizeWindow().catch(() => setError('Não foi possível minimizar a janela.'))}>—</button>
            <button type="button" className="top-win-btn close" title="Sair"
              onClick={() => void closeWindow().catch(() => setError('Não foi possível sair.'))}>×</button>
          </div>}
        </header>

        <div className="dash-viewport" key={view}>
          {error && <p className="control-feedback" role="alert">{error}</p>}
          {view === 'overview' && <Overview onNavigate={navigate} onOpenGuide={openGuide}
            onAddComputer={() => { navigate('devices'); setAddingComputer(true); }} />}
          {view === 'devices' && <Controls onOpenGuide={openGuide} addingComputer={addingComputer} />}
          {view === 'games' && <Games initialQuery={searchQuery} onOpenGuide={() => openGuide('games')} />}
          {view === 'automations' && <Automations />}
          {view === 'guides' && <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={navigate} />}
        </div>
        {native && import.meta.env.PROD && <AppUpdates />}
      </div>
    </section>
    {!native && <aside className="preview-label">SYNC SYSTEM · MODO PRÉVIA</aside>}
  </main>;
}
