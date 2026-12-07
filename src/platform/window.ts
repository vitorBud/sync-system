import { isTauri, invoke } from '@tauri-apps/api/core';
export const native = isTauri();
export async function dragWindow() {
  if (native) {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().startDragging();
  }
}
export async function minimizeWindow() {
  if (native) await invoke('minimize_window');
}
export async function readMaximized() {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  return getCurrentWindow().isMaximized();
}
export async function toggleMaximizeWindow() {
  await invoke('toggle_maximize_window');
}
export async function closeWindow() {
  if (native) await invoke('quit_app');
}
