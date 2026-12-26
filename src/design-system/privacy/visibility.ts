import { useEffect } from 'react';
import { invoke } from '../../platform/invoke.ts';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { native, windowsDesktop } from '../../platform/window';
import { useMotionSettings } from '../motion/MotionProvider';

let revision = 0;
const listeners = new Set<() => void>();

export const sensitiveRevision = () => revision;
export function subscribeSensitive(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function hideSensitiveValues() {
  revision += 1;
  listeners.forEach(listener => listener());
}

let activeReveals = 0;
let lockTimer: number | undefined;
let checkingLock = false;

async function checkWindowsLock() {
  if (checkingLock || !activeReveals) return;
  checkingLock = true;
  try {
    if (await invoke<boolean | null>('privacy_session_unlocked') === false) hideSensitiveValues();
  } catch { /* Browser and native focus events still hide revealed values. */ }
  finally { checkingLock = false; }
}

export function watchSessionLock() {
  if (!windowsDesktop) return;
  activeReveals += 1;
  if (activeReveals === 1) {
    void checkWindowsLock();
    lockTimer = window.setInterval(() => void checkWindowsLock(), 750);
  }
  return () => {
    activeReveals -= 1;
    if (!activeReveals) window.clearInterval(lockTimer);
  };
}

export function usePrivacyLifecycle() {
  const { window: motionWindow } = useMotionSettings();
  useEffect(() => {
    if (!motionWindow.visible || !motionWindow.focused) hideSensitiveValues();
  }, [motionWindow.visible, motionWindow.focused]);

  useEffect(() => {
    const hideIfHidden = () => { if (document.hidden) hideSensitiveValues(); };
    const hideOnPanelClose = (event: Event) => {
      if (event.target instanceof HTMLDetailsElement && !event.target.open) hideSensitiveValues();
    };
    window.addEventListener('blur', hideSensitiveValues);
    window.addEventListener('focus', hideSensitiveValues);
    window.addEventListener('pagehide', hideSensitiveValues);
    document.addEventListener('visibilitychange', hideIfHidden);
    document.addEventListener('toggle', hideOnPanelClose, true);
    let active = true;
    let dispose: (() => void) | undefined;
    let forget: (() => void) | undefined;
    if (native) {
      // O sistema avisou que a tela foi bloqueada ou que o computador vai suspender.
      void listen('system:away', hideSensitiveValues)
        .then(unlisten => { if (active) forget = unlisten; else unlisten(); }).catch(() => {});
      void getCurrentWindow().onFocusChanged(({ payload }) => {
        if (active && !payload) hideSensitiveValues();
      }).then(unlisten => { if (active) dispose = unlisten; else unlisten(); }).catch(() => {});
    }
    return () => {
      active = false;
      dispose?.();
      forget?.();
      window.removeEventListener('blur', hideSensitiveValues);
      window.removeEventListener('focus', hideSensitiveValues);
      window.removeEventListener('pagehide', hideSensitiveValues);
      document.removeEventListener('visibilitychange', hideIfHidden);
      document.removeEventListener('toggle', hideOnPanelClose, true);
    };
  }, []);
}
