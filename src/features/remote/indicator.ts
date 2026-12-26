// O aviso de sessão, numa janela própria e sem React: precisa abrir rápido e funcionar sozinho.
import { listed, loadLanguage } from '../../i18n/language.ts';
import { invoke } from '../../platform/invoke.ts';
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
  element('who').textContent = `${label ?? 'Um computador pareado'} está ${listed(doing)} este computador`;
  element('how').textContent = stopLetter ? `Encerrar pelo teclado: ${stopKeys(stopLetter, mac)}` : '';
}

stop.addEventListener('click', () => {
  stop.disabled = true;
  void invoke('remote_stop').catch(() => { stop.disabled = false; });
});
void loadLanguage().then(() => {
  document.title = 'SYNC: acesso remoto ativo';
  element('who').textContent = 'Um computador pareado está vendo esta tela';
  stop.textContent = 'Encerrar';
  void show().catch(() => {});
  // O controle pode ser retirado durante a sessão.
  window.setInterval(() => void show().catch(() => {}), 1_500);
});
element('notice').addEventListener('pointerdown', event => {
  if (event.button === 0 && !(event.target as Element).closest('button')) void invoke('remote_move_notice').catch(() => {});
});
