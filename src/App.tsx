import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { NavigationDock } from './components/layout/NavigationDock';
import { SpatialBackground } from './components/layout/SpatialBackground';
import { TopBar } from './components/layout/TopBar';
import { viewTitle, type PanelView } from './components/layout/navigation';
import { readOrbMotion, saveOrbMotion, type OrbMotion } from './components/SyncOrb/motion';
import { Controls, type DeviceEntry } from './features/controls/Controls';
import { Games } from './features/games/Games';
import { Automations } from './features/automations/Automations';
import { Guides, type GuideTopic } from './features/guides/Guides';
import { Overview } from './features/overview/Overview';
import { Settings } from './features/settings/Settings';
import { Memory } from './features/memory/Memory';
import { AppUpdates } from './features/updates/AppUpdates';
import { macTitlebar, native } from './platform/window';

export function App() {
  const [view, setView] = useState<PanelView>('overview');
  const [deviceEntry, setDeviceEntry] = useState<DeviceEntry>();
  const [orbMotion, setOrbMotion] = useState(readOrbMotion);
  const [guideTopic, setGuideTopic] = useState<GuideTopic>('remote');
  const [searchQuery, setSearchQuery] = useState('');
  const [error, setError] = useState('');
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const content = useRef<HTMLElement>(null);

  useLayoutEffect(() => {
    document.documentElement.dataset.runtime = native ? 'native' : 'browser';
  }, []);

  useLayoutEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [view]);

  function navigate(tab: PanelView) {
    setDeviceEntry(undefined);
    setSearchQuery('');
    setView(tab);
  }

  function openGuide(topic: GuideTopic) {
    setGuideTopic(topic);
    navigate('guides');
  }

  function openDevices(entry?: DeviceEntry) {
    navigate('devices');
    setDeviceEntry(entry);
  }

  function changeOrbMotion(motion: OrbMotion) {
    setOrbMotion(motion);
    saveOrbMotion(motion);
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

  return <div className="app-window" data-chrome={macTitlebar ? 'mac' : 'custom'} data-motion={orbMotion}>
    <SpatialBackground />
    <TopBar title={viewTitle(view)} showSearch={view !== 'games'} query={searchQuery}
      onQueryChange={setSearchQuery} onSearch={handleSearchSubmit} onError={setError} />
    <main className="app-content" data-view={view} ref={content}>
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="app-page" key={view}>
        {view === 'overview' && <Overview motion={orbMotion} onOpenDevices={openDevices} />}
        {view === 'devices' && <Controls onOpenGuide={openGuide} entry={deviceEntry} />}
        {view === 'memory' && <Memory />}
        {view === 'games' && <Games initialQuery={searchQuery} onOpenGuide={() => openGuide('games')} />}
        {view === 'automations' && <Automations />}
        {view === 'guides' && <Guides key={guideTopic} initialTopic={guideTopic} onNavigate={navigate} />}
        {view === 'settings' && <Settings orbMotion={orbMotion} onOrbMotionChange={changeOrbMotion} />}
      </div>
      <AppUpdates visible={view === 'settings'} onAvailability={setUpdateAvailable} />
    </main>
    <footer className="dock-area">
      <NavigationDock view={view} onNavigate={navigate} updateAvailable={updateAvailable} />
    </footer>
  </div>;
}
