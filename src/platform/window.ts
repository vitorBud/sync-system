import { isTauri } from '@tauri-apps/api/core';
import { invoke } from './invoke.ts';
export const native = isTauri();
export const windowsDesktop = native && /Windows/.test(navigator.userAgent);
export const macTitlebar = native && /Macintosh/.test(navigator.userAgent);
export async function dragWindow() {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().startDragging();
}
export async function minimizeWindow() {
  if (native) await invoke('minimize_window');
}
export async function readMaximized() {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const window = getCurrentWindow();
  return await window.isMaximized() || (macTitlebar && await window.isFullscreen());
}
export async function toggleMaximizeWindow() {
  await invoke('toggle_maximize_window');
}
export async function closeWindow() {
  if (native) await invoke('quit_app');
}
