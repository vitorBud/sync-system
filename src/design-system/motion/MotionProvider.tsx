import { createContext, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { native } from '../../platform/window';
import { effectiveMotion, motionKey, motionQuery, parseMotionPreference, type MotionPreference } from './preferences';
import { watchRest } from './rest';
import { latestVisibility, windowCanPaint } from './visibility';

type WindowMotion = {
  visible: boolean;
  focused: boolean;
  source: 'browser' | 'pending' | 'native' | 'fallback';
};

export type OrbDiagnostics = {
  state: 'running' | 'paused' | 'static' | 'canvas-unavailable' | 'unmounted';
  context: 'webgl' | '2d' | 'unavailable' | 'lost';
  quality: string;
  particles: number;
  pixelRatio: number;
  size: string;
  inView: boolean;
  fps?: number;
  frameMs?: number;
  paintMs?: number;
};

const readSystem = () => window.matchMedia?.(motionQuery).matches ?? false;
function subscribeSystem(notify: () => void) {
  const query = window.matchMedia?.(motionQuery);
  if (!query) return () => {};
  if (typeof query.addEventListener !== 'function') {
    query.addListener?.(notify);
    return () => query.removeListener?.(notify);
  }
  query.addEventListener('change', notify);
  return () => query.removeEventListener('change', notify);
}

function useWindowMotion() {
  const [state, setState] = useState<WindowMotion>(() => ({
    visible: !document.hidden, focused: document.hasFocus(), source: native ? 'pending' : 'browser',
  }));
  useEffect(() => {
    let nativeVisible: boolean | null = null;
    let source: WindowMotion['source'] = native ? 'pending' : 'browser';
    let cleanup = false;
    let retry: number | undefined;
    const listeners: (() => void)[] = [];
    const currentWindow = native ? getCurrentWindow() : null;
    const stopRetry = () => { window.clearTimeout(retry); retry = undefined; };
    const pending = latestVisibility(async () => {
      if (!currentWindow) return true;
      const [visible, minimized] = await Promise.allSettled([currentWindow.isVisible(), currentWindow.isMinimized()]);
      if ((visible.status === 'fulfilled' && !visible.value) || (minimized.status === 'fulfilled' && minimized.value)) {
        return false;
      }
      if (visible.status === 'rejected' || minimized.status === 'rejected') throw Error('Window visibility unavailable.');
      return true;
    }, (visible, result) => {
      nativeVisible = visible;
      source = result;
      update();
    });

    function update() {
      const visible = windowCanPaint(document.hidden, nativeVisible);
      const focused = document.hasFocus();
      setState(previous => previous.visible === visible && previous.focused === focused && previous.source === source
        ? previous : { visible, focused, source });
      // A webview can miss a restore event when using the taskbar. Recheck only while
      // native and browser visibility disagree.
      if (nativeVisible === false && !document.hidden) {
        retry ??= window.setTimeout(() => { retry = undefined; pending.refresh(); }, 1500);
      } else {
        stopRetry();
      }
    }

    function refresh() {
      update();
      if (currentWindow) pending.refresh();
    }
    function addListener(unlisten: Promise<() => void>) {
      void unlisten.then(remove => { if (cleanup) remove(); else listeners.push(remove); }).catch(() => {});
    }

    document.addEventListener('visibilitychange', refresh);
    window.addEventListener('pageshow', refresh);
    window.addEventListener('focus', refresh);
    window.addEventListener('blur', refresh);
    window.addEventListener('resize', refresh);
    if (currentWindow) {
      addListener(currentWindow.onFocusChanged(refresh));
      addListener(currentWindow.onResized(refresh));
    }
    refresh();
    return () => {
      cleanup = true;
      stopRetry();
      pending.dispose();
      for (const remove of listeners) remove();
      document.removeEventListener('visibilitychange', refresh);
      window.removeEventListener('pageshow', refresh);
      window.removeEventListener('focus', refresh);
      window.removeEventListener('blur', refresh);
      window.removeEventListener('resize', refresh);
    };
  }, []);
  return state;
}

type MotionContext = {
  preference: MotionPreference;
  mode: MotionPreference;
  systemReduced: boolean;
  window: WindowMotion;
  /** Ninguém interage há um tempo: o que é só ambiente descansa. */
  resting: boolean;
  setPreference: (mode: MotionPreference) => void;
  orb: { current: OrbDiagnostics | null };
};

const Motion = createContext<MotionContext | null>(null);

export function MotionProvider({ children }: { children: ReactNode }) {
  const [preference, setPreference] = useState(() => {
    try { return parseMotionPreference(localStorage.getItem(motionKey)); }
    catch { return 'automatic'; }
  });
  const systemReduced = useSyncExternalStore(subscribeSystem, readSystem, () => false);
  const window = useWindowMotion();
  const orb = useRef<OrbDiagnostics | null>(null);
  const [idle, setIdle] = useState(false);
  useEffect(() => watchRest(globalThis.window, setIdle), []);
  // Quem escolheu o movimento completo não quer que ele pare.
  const resting = idle && preference !== 'full';

  const value = useMemo(() => ({
    preference, systemReduced, window, resting, orb,
    mode: effectiveMotion(preference, systemReduced),
    setPreference(mode: MotionPreference) {
      setPreference(mode);
      try { localStorage.setItem(motionKey, mode); }
      catch { /* The current session still keeps this choice. */ }
    },
  }), [preference, systemReduced, window, resting]);

  return <Motion.Provider value={value}>{children}</Motion.Provider>;
}

export function useMotionSettings() {
  const value = useContext(Motion);
  if (!value) throw Error('MotionProvider is required.');
  return value;
}
