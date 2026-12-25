import { native } from './window';

/** Chama `load` quando o backend avisa uma mudança, juntando avisos muito próximos. */
export function onBackendChange(events: readonly string[], load: () => void) {
  if (!native) return () => {};
  let active = true;
  let timer: number | undefined;
  let dispose: (() => void)[] = [];
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    const notify = () => {
      if (timer !== undefined || !active) return;
      timer = window.setTimeout(() => { timer = undefined; load(); }, 120);
    };
    const unlisten = await Promise.all(events.map(event => listen(event, notify)));
    if (!active) { unlisten.forEach(stop => stop()); return; }
    dispose = unlisten;
    // Cobre o que mudou enquanto a escuta era registrada.
    load();
  }).catch(() => {});
  return () => { active = false; window.clearTimeout(timer); dispose.forEach(stop => stop()); };
}
