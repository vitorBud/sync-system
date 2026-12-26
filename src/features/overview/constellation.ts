import { listed } from '../../i18n/language.ts';
import type { IconName } from '../../components/layout/Icon.tsx';
import type { RemoteDevice } from '../../core/connectivity.ts';

type Point = { x: number; y: number };
export type Placement = {
  core: Point & { r: number };
  modules: Point[];
  computers: (Point & { links: Point[] })[];
};

/** Espaço entre dois computadores a partir do qual as funções ligadas cabem em volta deles. */
const ORBIT = 104;
const LABEL = 132;
const angles = [-90, 90, -138, 138, -42, 42].map(degrees => degrees * Math.PI / 180);

/** Quantos computadores cabem no mapa sem sobrepor nomes. O resto fica na lista. */
export function mapCapacity(height: number) {
  return Math.min(6, Math.max(1, Math.floor((height - 16) / 62)));
}

/**
 * Este computador no centro, as funções dele à esquerda e os outros computadores à direita.
 * `inset` é a faixa à esquerda ocupada pelos painéis.
 */
export function placeConstellation({ width, height, inset, modules, links }: {
  width: number; height: number; inset: number; modules: number;
  /** Funções ligadas com cada computador, na ordem do mapa. */
  links: readonly number[];
}): Placement {
  const free = width - inset;
  const core = { x: inset + free * 0.45, y: height / 2, r: Math.round(Math.min(118, Math.max(46, Math.min(height * 0.21, free * 0.15)))) };
  const arc = (count: number, step: number, reach: number, side: 1 | -1) => Array.from({ length: count }, (_, index) => {
    const dy = (index - (count - 1) / 2) * step;
    const half = Math.max(step, (count - 1) / 2 * step * 1.45);
    return { x: core.x + side * Math.sqrt(1 - (dy / half) ** 2) * reach, y: core.y + dy };
  });
  const moduleStep = Math.min(88, (height - 40) / Math.max(1, modules));
  const left = arc(modules, moduleStep, Math.max(core.r + 58, free * 0.25), -1)
    .map(point => ({ x: Math.max(inset + LABEL, point.x), y: point.y }));
  const step = Math.min(176, (height - 24) / Math.max(1, links.length));
  const right = arc(links.length, step, Math.max(core.r + 70, free * 0.31), 1).map((point, index) => {
    // Um leve desencontro evita que os nomes formem uma coluna.
    const x = Math.min(width - LABEL - 26, point.x + (links.length > 1 && index % 2 ? 20 : 0));
    const around = step >= ORBIT ? links[index] : 0;
    return { x, y: point.y, links: angles.slice(0, around).map(angle => ({ x: x + Math.cos(angle) * 40, y: point.y + Math.sin(angle) * 40 })) };
  });
  return { core, modules: left, computers: right };
}

export type Link = { id: string; icon: IconName; text: string };
export type LinkFacts = {
  clipboard?: { send: boolean; receive: boolean };
  remote?: { permission: { view: boolean; control: boolean; audio: boolean }; unattended: boolean };
  storage?: boolean;
  /** Projetos divididos com este computador. */
  projects?: number;
  rustdesk: boolean;
  wake: boolean;
};

const items = (value: number) => value.toLocaleString('pt-BR');

/** O que está ligado entre este computador e outro. Só entra o que foi confirmado localmente, nunca uma suposição. */
export function deviceLinks(device: RemoteDevice, facts: LinkFacts): Link[] {
  const links: Link[] = [];
  const sync = device.peer?.sync;
  if (sync && (sync.sharedFiles > 0 || sync.receivedFiles > 0)) {
    const parts = [sync.sharedFiles > 0 && `você compartilha ${items(sync.sharedFiles)}`, sync.receivedFiles > 0 && `recebeu ${items(sync.receivedFiles)}`].filter(part => part !== false);
    links.push({ id: 'files', icon: 'file', text: `Nomes de arquivos: ${listed(parts)}` });
  }
  if (facts.clipboard?.send || facts.clipboard?.receive) {
    const { send, receive } = facts.clipboard;
    links.push({ id: 'clipboard', icon: 'clipboard', text: `Área de transferência: ${send && receive ? 'envia e recebe' : send ? 'envia' : 'recebe'}` });
  }
  if (facts.projects) links.push({ id: 'workspace', icon: 'workspace', text: facts.projects === 1 ? 'Divide 1 projeto no Workspace' : `Divide ${items(facts.projects)} projetos no Workspace` });
  if (facts.remote?.permission.view) {
    links.push({ id: 'remote', icon: 'eye', text: `Pode ver ${facts.remote.permission.control ? 'e controlar ' : ''}esta tela${facts.remote.unattended ? ', sem ninguém aceitar' : ''}` });
  }
  if (facts.storage) links.push({ id: 'storage', icon: 'storage', text: 'Pode ver os totais de armazenamento' });
  if (facts.rustdesk) links.push({ id: 'rustdesk', icon: 'connect', text: 'Acesso pelo RustDesk configurado' });
  if (facts.wake) links.push({ id: 'wake', icon: 'power', text: 'Despertar pela rede configurado' });
  return links;
}
