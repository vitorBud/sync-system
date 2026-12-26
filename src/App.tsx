import { Activity, lazy, useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { hideSensitiveValues, usePrivacyLifecycle } from './design-system/privacy/visibility';
import { flushSync } from 'react-dom';
import { Sidebar } from './components/layout/Sidebar';
import { SpatialBackground } from './components/layout/SpatialBackground';
import { Page } from './components/Page';
import { TopBar } from './components/layout/TopBar';
import { navigation, viewTitle, type PanelView } from './components/layout/navigation';
import { useMotionSettings } from './design-system/motion/MotionProvider';
import type { DeviceEntry } from './features/controls/Controls';
import type { GamesEntry } from './features/games/Games';
import type { AutomationEntry } from './features/automations/Automations';
import type { ClipboardEntry } from './features/clipboard/Clipboard';
import type { GuideTopic } from './features/guides/topics';
import { Overview } from './features/overview/Overview';
import type { StorageEntry } from './features/storage/Storage';
import type { WorkspaceEntry } from './features/workspace/Workspace';
import { AppUpdates } from './features/updates/AppUpdates';
import { dragWindow, macTitlebar, native } from './platform/window';
import { ConnectProvider, useConnect } from './features/connect/useConnect';
import { DropSend } from './features/connect/DropSend';
import { PendingActions } from './features/connect/PendingActions';
import { actionCount, pendingActions } from './features/connect/pending';
import { RemoteProvider } from './features/remote/useRemote';
import { RemoteComputersProvider } from './features/controls/useRemoteComputers';
import { CommandCenter } from './features/commands/CommandCenter';
import { Restarted } from './features/recovery/Restarted';
import { InitialSetup } from './features/setup/InitialSetup';
import { isPaletteShortcut } from './features/commands/commands';

// Cada módulo é carregado quando abre. A Visão Geral vem com o aplicativo.
const loaders = {
  Controls: () => import('./features/controls/Controls'),
  Games: () => import('./features/games/Games'),
  Automations: () => import('./features/automations/Automations'),
  Clipboard: () => import('./features/clipboard/Clipboard'),
  Guides: () => import('./features/guides/Guides'),
  Settings: () => import('./features/settings/Settings'),
  Memory: () => import('./features/memory/Memory'),
  Storage: () => import('./features/storage/Storage'),
  Workspace: () => import('./features/workspace/Workspace'),
};
const Controls = lazy(() => loaders.Controls().then(module => ({ default: module.Controls })));
const Games = lazy(() => loaders.Games().then(module => ({ default: module.Games })));
const Automations = lazy(() => loaders.Automations().then(module => ({ default: module.Automations })));
const Clipboard = lazy(() => loaders.Clipboard().then(module => ({ default: module.Clipboard })));
const Guides = lazy(() => loaders.Guides().then(module => ({ default: module.Guides })));
const Settings = lazy(() => loaders.Settings().then(module => ({ default: module.Settings })));
const Memory = lazy(() => loaders.Memory().then(module => ({ default: module.Memory })));
const Storage = lazy(() => loaders.Storage().then(module => ({ default: module.Storage })));
const Workspace = lazy(() => loaders.Workspace().then(module => ({ default: module.Workspace })));

function Navigation(props: Omit<Parameters<typeof Sidebar>[0], 'pending'>) {
  const { status } = useConnect();
  return <Sidebar {...props} pending={actionCount(pendingActions(status))} />;
}

export function App() {
  const [route, setRoute] = useState<{ view: PanelView; visited: PanelView[]; direction: 'forward' | 'back' }>({
    view: 'overview', visited: ['overview'], direction: 'forward',
  });
  const { view } = route;
  const motion = useMotionSettings();
  usePrivacyLifecycle();
  const [deviceEntry, setDeviceEntry] = useState<DeviceEntry>();
  const [automationEntry, setAutomationEntry] = useState<AutomationEntry>();
  const [clipboardEntry, setClipboardEntry] = useState<ClipboardEntry>();
  const [storageEntry, setStorageEntry] = useState<StorageEntry>();
  const [workspaceEntry, setWorkspaceEntry] = useState<WorkspaceEntry>();
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('start');
  const [searchQuery, setSearchQuery] = useState('');
  const [gamesEntry, setGamesEntry] = useState<GamesEntry>();
  const [error, setError] = useState('');
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  const content = useRef<HTMLElement>(null);
  const scroll = useRef<Partial<Record<PanelView, number>>>({});
  const focusContent = useRef(false);

  useLayoutEffect(() => {
    document.documentElement.dataset.runtime = native ? 'native' : 'browser';
  }, []);

  // Ctrl+K no Windows, ⌘K no macOS. Não abre por cima de outro diálogo.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!isPaletteShortcut(event, macTitlebar || /Macintosh/.test(navigator.userAgent))) return;
      event.preventDefault();
      if (document.querySelector('dialog[open]')) return;
      setPaletteOpen(true);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  useLayoutEffect(() => {
    if (!content.current) return;
    content.current.scrollTop = scroll.current[view] ?? 0;
    if (focusContent.current) content.current.focus({ preventScroll: true });
    focusContent.current = false;
  }, [view]);

  // Com a primeira tela pronta, os outros módulos são preparados para abrir sem espera.
  useEffect(() => {
    const timer = window.setTimeout(() => { for (const load of Object.values(loaders)) void load().catch(() => {}); }, 1_500);
    return () => window.clearTimeout(timer);
  }, []);

  const closeSetup = useCallback(() => setSetupOpen(false), []);
  const openSetup = useCallback(() => setSetupOpen(true), []);
  const closePalette = useCallback(() => setPaletteOpen(false), []);

  function navigate(tab: PanelView) {
    setDeviceEntry(undefined);
    setAutomationEntry(undefined);
    setClipboardEntry(undefined);
    setStorageEntry(undefined);
    setWorkspaceEntry(undefined);
    setSearchQuery('');
    if (view === tab) return;
    flushSync(hideSensitiveValues);
    if (content.current) {
      scroll.current[view] = content.current.scrollTop;
      focusContent.current = content.current.contains(document.activeElement);
    }
    setRoute(current => ({
      view: tab,
      visited: current.visited.includes(tab) ? current.visited : [...current.visited, tab],
      direction: navigation.findIndex(item => item.id === tab) < navigation.findIndex(item => item.id === current.view)
        ? 'back' : 'forward',
    }));
  }

  function openGames(entry: GamesEntry) {
    navigate('games');
    setGamesEntry(entry);
  }

  function openGuide(topic: GuideTopic) {
    setGuideTopic(topic);
    navigate('guides');
  }

  function openDevices(entry?: DeviceEntry) {
    navigate('devices');
    setDeviceEntry(entry);
  }

  function openAutomations(entry: AutomationEntry) {
    navigate('automations');
    setAutomationEntry(entry);
  }

  function openClipboard(entry: ClipboardEntry) {
    navigate('clipboard');
    setClipboardEntry(entry);
  }

  function openStorage(entry: StorageEntry) {
    navigate('storage');
    setStorageEntry(entry);
  }

  function openWorkspace(entry: WorkspaceEntry) {
    navigate('workspace');
    setWorkspaceEntry(entry);
  }

  function handleSearchSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const query = searchQuery.trim().toLowerCase();
    if (!query) return;
    if (/rustdesk/.test(query)) {
      openGuide('remote');
    } else if (/acesso remoto/.test(query)) {
      openGuide('screen');
    } else if (/conectar|parear/.test(query)) {
      openGuide('start');
    } else if (/wake.on.lan|despertar|acordar/.test(query)) {
      openGuide('wol');
    } else {
      openGames({ type: 'search', query });
    }
  }

  const pages = {
    overview: <Overview onOpenDevices={openDevices} onNavigate={navigate} onOpenWorkspace={openWorkspace} />,
    devices: <Controls onOpenGuide={openGuide} entry={deviceEntry} />,
    clipboard: <Clipboard entry={clipboardEntry} onOpenDevices={() => navigate('devices')} />,
    workspace: <Workspace entry={workspaceEntry} onOpenDevices={() => navigate('devices')} />,
    memory: <Memory onNavigate={navigate} />,
    storage: <Storage entry={storageEntry} onOpenDevices={() => navigate('devices')} />,
    games: <Games entry={gamesEntry} onOpenGuide={() => openGuide('games')} onOpenDevices={() => navigate('devices')} onOpenStorage={() => navigate('storage')} />,
    automations: <Automations entry={automationEntry} />,
    guides: <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={navigate} onOpenSetup={openSetup} />,
    settings: <Settings onOpenDevices={() => navigate('devices')} onOpenSetup={openSetup} />,
  };

  return <ConnectProvider><RemoteComputersProvider><RemoteProvider><div className="app-window" data-chrome={macTitlebar ? 'mac' : 'custom'} data-motion={motion.mode}
    data-window-hidden={!motion.window.visible || undefined} data-resting={motion.resting || undefined} onPointerDown={event => {
      if (!native || event.button !== 0 || !(event.target instanceof Element)) return;
      if (!event.target.closest('.topbar, .sidebar') || event.target.closest('form, button, .window-actions')) return;
      setError('');
      void dragWindow().catch(() => setError('Não foi possível mover a janela.'));
    }}>
    <SpatialBackground />
    <Navigation view={view} onNavigate={navigate} onOpenCommands={() => setPaletteOpen(true)} updateAvailable={updateAvailable} />
    <TopBar title={viewTitle(view)} showSearch={view !== 'games' && view !== 'memory'} query={searchQuery}
      onQueryChange={setSearchQuery} onSearch={handleSearchSubmit} onError={setError}
      onHome={view === 'overview' ? undefined : () => navigate('overview')} />
    {paletteOpen && <CommandCenter onClose={closePalette} onNavigate={navigate} onOpenDevices={openDevices} onOpenAutomations={openAutomations} onOpenClipboard={openClipboard} onOpenStorage={openStorage} onOpenWorkspace={openWorkspace}
      onOpenGuide={openGuide} onOpenGames={openGames} onOpenSetup={openSetup} />}
    <InitialSetup open={setupOpen} onOpen={openSetup} onClose={closeSetup} />
    <main className="app-content" data-view={view} ref={content} tabIndex={-1} aria-label={viewTitle(view)}>
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <Restarted />
      {route.visited.map(page => <Activity key={page} mode={page === view ? 'visible' : 'hidden'}>
        <div className="app-page" data-panel={page} data-enter={page === view ? route.direction : undefined}>
          <Page>{pages[page]}</Page>
        </div>
      </Activity>)}
      <AppUpdates visible={view === 'settings'} onAvailability={setUpdateAvailable} />
    </main>
    <DropSend />
    <div className="pending-area">
      <PendingActions compact={view === 'devices'} onReview={() => openDevices({ type: 'connect' })} />
    </div>
  </div></RemoteProvider></RemoteComputersProvider></ConnectProvider>;
}
