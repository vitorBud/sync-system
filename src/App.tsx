import { Activity, useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { hideSensitiveValues, usePrivacyLifecycle } from './design-system/privacy/visibility';
import { flushSync } from 'react-dom';
import { Sidebar } from './components/layout/Sidebar';
import { SpatialBackground } from './components/layout/SpatialBackground';
import { TopBar } from './components/layout/TopBar';
import { navigation, viewTitle, type PanelView } from './components/layout/navigation';
import { useMotionSettings } from './design-system/motion/MotionProvider';
import { Controls, type DeviceEntry } from './features/controls/Controls';
import { Games, type GamesEntry } from './features/games/Games';
import { Automations, type AutomationEntry } from './features/automations/Automations';
import { Clipboard, type ClipboardEntry } from './features/clipboard/Clipboard';
import { Guides, type GuideTopic } from './features/guides/Guides';
import { Overview } from './features/overview/Overview';
import { Settings } from './features/settings/Settings';
import { Memory } from './features/memory/Memory';
import { Storage, type StorageEntry } from './features/storage/Storage';
import { Workspace, type WorkspaceEntry } from './features/workspace/Workspace';
import { AppUpdates } from './features/updates/AppUpdates';
import { dragWindow, macTitlebar, native } from './platform/window';
import { ConnectProvider, useConnect } from './features/connect/useConnect';
import { DropSend } from './features/connect/DropSend';
import { PendingActions } from './features/connect/PendingActions';
import { actionCount, pendingActions } from './features/connect/pending';
import { RemoteProvider } from './features/remote/useRemote';
import { RemoteComputersProvider } from './features/controls/useRemoteComputers';
import { CommandCenter } from './features/commands/CommandCenter';
import { InitialSetup } from './features/setup/InitialSetup';
import { isPaletteShortcut } from './features/commands/commands';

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
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('remote');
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
    if (/rustdesk|acesso remoto|conectar computadores|sincronizar/.test(query)) {
      openGuide('remote');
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
    guides: <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={navigate} />,
    settings: <Settings onOpenDevices={() => navigate('devices')} onOpenSetup={openSetup} />,
  };

  return <ConnectProvider><RemoteComputersProvider><RemoteProvider><div className="app-window" data-chrome={macTitlebar ? 'mac' : 'custom'} data-motion={motion.mode}
    data-window-hidden={!motion.window.visible || undefined} onPointerDown={event => {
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
      {route.visited.map(page => <Activity key={page} mode={page === view ? 'visible' : 'hidden'}>
        <div className="app-page" data-panel={page} data-enter={page === view ? route.direction : undefined}>
          {pages[page]}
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
