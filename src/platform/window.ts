import { isTauri, invoke } from '@tauri-apps/api/core';
export const native = isTauri();
export async function resizePanel(expanded: boolean, width?: number, height?: number) {
  if (native) await invoke('resize_panel', { expanded, width, height });
}
export async function dragWindow() {
  if (native) {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().startDragging();
  }
}
export async function hideWindow() {
  if (native) await invoke('hide_widget');
}
export async function closeWindow() {
  if (native) await invoke('quit_app');
}