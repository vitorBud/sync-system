import { useEffect, useSyncExternalStore } from 'react';
import { ControlCenter } from '../../core/controlCenter';
import { controlTransport } from '../../platform/controlTransport';
import { native } from '../../platform/window';

export const controlCenter = new ControlCenter(controlTransport);
export function useControlCenter() {
  const state = useSyncExternalStore(controlCenter.subscribe, controlCenter.getSnapshot);
  const watchWake = native && !!state.settings?.wakeTarget;
  useEffect(() => {
    void controlCenter.refresh();
  }, []);
  useEffect(() => {
    if (!watchWake) return;
    const refresh = () => { if (!document.hidden) void controlCenter.refreshAvailability(); };
    window.addEventListener('online', refresh);
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', refresh);
    const timer = window.setInterval(refresh, 15_000);
    return () => {
      window.removeEventListener('online', refresh);
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', refresh);
      window.clearInterval(timer);
    };
  }, [watchWake]);
  return { ...state, controlCenter };
}
