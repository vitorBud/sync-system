// O aviso de sessão, numa janela própria e sem React: precisa abrir rápido e funcionar sozinho.
import { invoke } from '@tauri-apps/api/core';
import type { ActiveSession } from './api';
import { stopKeys } from './text';
import './indicator.css';

const element = (id: string) => document.getElementById(id)!;
const mac = /Macintosh/.test(navigator.userAgent);
const stop = element('stop') as HTMLButtonElement;

async function show() {
  const { active, label, stopLetter } = await invoke<{ active: ActiveSession | null; label: string | null; stopLetter: string | null }>('remote_notice');
  if (!active) return;
  const doing = ['vendo', ...(active.control ? ['controlando'] : []), ...(active.audio ? ['ouvindo'] : [])];
  element('who').textContent = `${label ?? 'Um computador pareado'} está ${doing.length === 1 ? doing[0]
    : `${doing.slice(0, -1).join(', ')} e ${doing.at(-1)}`} este computador`;
  element('how').textContent = stopLetter ? `Encerrar pelo teclado: ${stopKeys(stopLetter, mac)}` : '';
}

stop.addEventListener('click', () => {
  stop.disabled = true;
  void invoke('remote_stop').catch(() => { stop.disabled = false; });
});
// O controle pode ser retirado durante a sessão.
void show().catch(() => {});
window.setInterval(() => void show().catch(() => {}), 1_500);
element('notice').addEventListener('pointerdown', event => {
  if (event.button === 0 && !(event.target as Element).closest('button')) void invoke('remote_move_notice').catch(() => {});
});
