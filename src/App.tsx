import { useEffect, useRef, useState, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { Notes } from './features/notes/Notes';
import { Controls } from './features/controls/Controls';
import { Games } from './features/games/Games';
import { Automations } from './features/automations/Automations';
import { Guides, type GuideTopic } from './features/guides/Guides';
import { closeWindow, dragWindow, hideWindow, native, resizePanel } from './platform/window';

const syncLogo = new URL('../src-tauri/icons/sync-system.png', import.meta.url).href;

type PanelView = 'devices' | 'games' | 'automations' | 'guides' | 'personal';

const EXPANDED_WIDTH = 980;
const EXPANDED_HEIGHT = 660;

const railItems: { id: PanelView; label: string; icon: ReactNode }[] = [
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
  {
    id: 'personal',
    label: 'Pessoal',
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <circle cx="12" cy="12" r="3" />
        <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z" />
      </svg>
    ),
  },
];

export function App() {
  const [expanded, setExpanded] = useState(false);
  const [focus, setFocus] = useState(false);
  const [view, setView] = useState<PanelView>('games');
  const [showMore, setShowMore] = useState(false);
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('remote');
  const [searchQuery, setSearchQuery] = useState('');
  const [error, setError] = useState('');
  const toggleRef = useRef<HTMLButtonElement>(null);
  const busy = useRef(false);
  const panelRef = useRef<HTMLElement>(null);

  useEffect(() => {
    document.documentElement.dataset.runtime = native ? 'native' : 'browser';
    if (!native) return;
    let unlisten: (() => void) | undefined;
    void import('@tauri-apps/api/event').then(async ({ listen }) => {
      unlisten = await listen<boolean>('automation:focus', event => {
        setFocus(Boolean(event.payload));
      });
    });
    return () => { unlisten?.(); };
  }, []);

  async function toggle(next: boolean) {
    if (busy.current || next === expanded) return;
    busy.current = true;
    let animation: Animation | undefined;
    try {
      if (next) {
        flushSync(() => {
          setView('games');
          setShowMore(false);
          setSearchQuery('');
          setExpanded(true);
        });
        const panel = panelRef.current;
        if (panel) panel.style.visibility = 'hidden';
        try {
          await resizePanel(true, EXPANDED_WIDTH, EXPANDED_HEIGHT);
        } catch (err) {
          flushSync(() => setExpanded(false));
          throw err;
        } finally {
          if (panel) panel.style.removeProperty('visibility');
        }
      } else {
        toggleRef.current?.focus();
      }
      if (!window.matchMedia('(prefers-reduced-motion: reduce)').matches && panelRef.current) {
        const collapsed = { opacity: 0, transform: 'translateY(-8px) scale(0.985)' };
        const open = { opacity: 1, transform: 'translateY(0) scale(1)' };
        animation = panelRef.current.animate(next ? [collapsed, open] : [open, collapsed], {
          duration: next ? 220 : 170,
          easing: next ? 'cubic-bezier(0.16, 1, 0.3, 1)' : 'cubic-bezier(0.4, 0, 1, 1)',
          fill: 'forwards',
        });
        await animation.finished;
      }
      if (!next) {
        await resizePanel(false);
        flushSync(() => setExpanded(false));
      }
      setError('');
    } catch { setError('Não foi possível atualizar o painel. Tente novamente.'); }
    finally {
      animation?.cancel();
      busy.current = false;
    }
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) { if (e.key === 'Escape' && expanded && !e.defaultPrevented && !document.querySelector('dialog[open]')) void toggle(false); }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [expanded]);

  function openGuide(topic: GuideTopic) {
    setGuideTopic(topic);
    setView('guides');
  }

  function handleSearchSubmit(e: React.FormEvent) {
    e.preventDefault();
    const q = searchQuery.trim().toLowerCase();
    if (!q) return;
    if (/rustdesk|acesso remoto|conectar computadores|sincronizar/.test(q)) { openGuide('remote'); return; }
    if (q.includes('ps5') || q.includes('playstation')) { openGuide('ps5'); return; }
    if (q.includes('led') || q.includes('tuya') || q.includes('smart')) { openGuide('tuya'); return; }
    if (q.includes('switch') || q.includes('sunshine')) { openGuide('switch'); return; }
    if (q.includes('auto') || q.includes('regra')) { setView('automations'); return; }
    setView('games');
  }

  function renderNavItem(item: (typeof railItems)[number]) {
    return (
      <button
        key={item.id}
        type="button"
        className={'rail-btn' + (view === item.id ? ' active' : '')}
        aria-label={item.label}
        title={item.label}
        aria-pressed={view === item.id}
        onClick={() => {
          if (item.id === 'games') {
            setSearchQuery('');
            setShowMore(false);
          }
          setView(item.id);
        }}
      >
        {item.icon}
      </button>
    );
  }

  const activeTitle = railItems.find(i => i.id === view)?.label ?? 'Sync System';

  return <main className={'shell' + (expanded ? ' is-expanded' : '')}>
    {!expanded && (
      <header className="widget dash-pill">
        <span className="grip" title="Arrastar janela" aria-hidden="true" onPointerDown={e => {
          if (e.button === 0) void dragWindow().catch(() => setError('Não foi possível mover a janela.'));
        }}>⠿</span>
        <button ref={toggleRef} className="widget-toggle" aria-expanded={expanded} aria-controls="panel"
          onClick={() => void toggle(true)}>
          <img className="sync-logo" src={syncLogo} alt="" draggable={false} />
          <span className="brand">SYNC<small>BIBLIOTECA DE JOGOS</small></span>
          <span className={'status-dot' + (focus ? ' focusing' : '')} />
          <span className="status">{focus ? 'Foco' : 'Pronto'}</span>
          <span className="chevron">+</span>
        </button>
      </header>
    )}

    {expanded && <section ref={panelRef} id="panel" className="dash-shell" aria-label="Sync System Hub">
      {/* Ultra-clean Icon Rail */}
      <aside className="icon-rail" aria-label="Navegação principal">
        <button type="button" className="rail-logo" title="Recolher (Esc)" onClick={() => void toggle(false)}>
          <img className="sync-logo" src={syncLogo} alt="" draggable={false} />
        </button>
        <nav className="rail-nav">
          {railItems.filter(item => item.id === 'games').map(renderNavItem)}
          <button
            type="button"
            className="rail-btn"
            aria-label="Mais recursos"
            title="Mais recursos"
            aria-expanded={showMore}
            aria-controls="more-features"
            onClick={() => setShowMore(!showMore)}
          >
            <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <circle cx="5" cy="12" r="1.8" />
              <circle cx="12" cy="12" r="1.8" />
              <circle cx="19" cy="12" r="1.8" />
            </svg>
          </button>
          <div id="more-features" className="rail-secondary" hidden={!showMore}>
            {railItems.filter(item => item.id !== 'games').map(renderNavItem)}
          </div>
        </nav>
      </aside>

      {/* Main Content Frame */}
      <div className="dash-body">
        <header className="dash-topbar">
          <span className="grip" title="Arrastar janela" aria-hidden="true" onPointerDown={e => {
            if (e.button === 0) void dragWindow().catch(() => setError('Não foi possível mover a janela.'));
          }}>⠿</span>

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
            <input
              type="search"
              placeholder="Buscar jogo ou guia…"
              value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)}
            />
          </form>}

          <div className="top-actions">
            <button ref={toggleRef} type="button" className="top-win-btn" title="Recolher para widget (Esc)" onClick={() => void toggle(false)}>—</button>
            {native && <button type="button" className="top-win-btn" title="Ocultar na bandeja" onClick={() => void hideWindow().catch(() => setError('Não foi possível ocultar o widget.'))}>⌄</button>}
            {native && <button type="button" className="top-win-btn close" title="Sair" onClick={() => void closeWindow().catch(() => setError('Não foi possível sair.'))}>×</button>}
          </div>
        </header>

        <div className="dash-viewport">
          {view === 'devices' && <Controls onOpenGuide={openGuide} />}
          {view === 'games' && <Games initialQuery={searchQuery} onOpenGuide={() => openGuide('games')} />}
          {view === 'automations' && <Automations />}
          {view === 'guides' && <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={tab => setView(tab)} />}
          {view === 'personal' && <div className="controls">
            <div className="section-heading"><span>PESSOAL &amp; FOCO</span></div>
            <section className="card focus-card">
              <div><span className="card-icon">◉</span><h2>Modo foco</h2><p>{focus ? 'Um passo de cada vez.' : 'Escolha o que merece sua atenção.'}</p></div>
              <button className="switch" role="switch" aria-checked={focus} aria-label="Modo foco" onClick={() => setFocus(!focus)}><span /></button>
            </section>
            <Notes />
          </div>}
        </div>
      </div>
    </section>}
    {error && <p className="error" role="alert">{error}</p>}
    {!native && <aside className="preview-label">SYNC SYSTEM · MODO PRÉVIA</aside>}
  </main>;
}
