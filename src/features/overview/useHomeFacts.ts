import { useEffect, useState } from 'react';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { automationsApi, type Overview as Automations } from '../automations/api';
import { clipboardApi, type Overview as Clipboard } from '../clipboard/api';
import { formatSize } from '../connect/transferText';
import { memoryApi } from '../memory/api';
import type { MemoryStatus } from '../memory/types';
import { storageApi, type Overview as Storage, type StoragePeer } from '../storage/api';
import { workspaceApi, type Overview as Workspace } from '../workspace/api';
import { decisions } from '../workspace/text';

export type HomeFacts = { automations?: Automations; clipboard?: Clipboard; memory?: MemoryStatus; storage?: Storage; storagePeers?: StoragePeer[]; workspace?: Workspace };

/** Estado de cada módulo para a Visão Geral. O que não respondeu fica sem valor, em vez de parecer desligado. */
export function useHomeFacts() {
  const [facts, setFacts] = useState<HomeFacts>({});
  useEffect(() => {
    if (!native) return;
    let active = true;
    const keep = <K extends keyof HomeFacts>(key: K, read: () => Promise<HomeFacts[K]>) => {
      let latest = 0;
      return () => {
        const id = ++latest;
        const set = (value?: HomeFacts[K]) => { if (active && id === latest) setFacts(current => ({ ...current, [key]: value })); };
        read().then(set, () => set(undefined));
      };
    };
    const automations = keep('automations', automationsApi.overview);
    const clipboard = keep('clipboard', clipboardApi.overview);
    const memory = keep('memory', memoryApi.status);
    const storage = keep('storage', storageApi.overview);
    const storagePeers = keep('storagePeers', storageApi.peers);
    const workspace = keep('workspace', workspaceApi.overview);
    const loadStorage = () => { storage(); storagePeers(); };
    const loadPeers = () => { clipboard(); storagePeers(); workspace(); };
    const loadAll = () => { automations(); memory(); loadStorage(); clipboard(); workspace(); };
    loadAll();
    const stops = [
      onBackendChange(['automations:changed'], automations), onBackendChange(['clipboard:changed'], clipboard),
      onBackendChange(['storage:changed'], loadStorage), onBackendChange(['connect:changed'], loadPeers),
      onBackendChange(['workspace:changed'], workspace),
    ];
    window.addEventListener('focus', loadAll);
    return () => { active = false; stops.forEach(stop => stop()); window.removeEventListener('focus', loadAll); };
  }, []);
  return facts;
}

const unread = 'Estado não lido';

export function moduleStates({ automations, clipboard, memory, storage, workspace }: HomeFacts) {
  const rules = automations?.rules.filter(rule => rule.enabled).length ?? 0;
  const disk = storage?.disks.find(space => space.system) ?? storage?.disks[0];
  const projects = workspace?.spaces.length ?? 0;
  const waiting = workspace?.spaces.reduce((sum, space) => sum + decisions(space), 0) ?? 0;
  return [
    { id: 'workspace', label: 'Workspace', icon: 'workspace', on: projects > 0,
      state: !workspace ? unread : waiting ? (waiting === 1 ? '1 decisão' : `${waiting} decisões`)
        : !projects ? 'Nenhum projeto' : projects === 1 ? '1 projeto' : `${projects} projetos` },
    { id: 'memory', label: 'Memória', icon: 'memory', on: !!memory?.enabled && !memory.paused,
      state: !memory || memory.database.state !== 'available' ? unread : !memory.enabled ? 'Desligada' : memory.paused ? 'Pausada' : 'Ligada' },
    { id: 'clipboard', label: 'Transferência', icon: 'clipboard', on: !!clipboard?.enabled && !clipboard.paused,
      state: !clipboard ? unread : !clipboard.enabled ? 'Desligada' : clipboard.paused ? 'Pausada' : 'Ligada' },
    { id: 'storage', label: 'Armazenamento', icon: 'storage', on: !!storage?.running || !!storage?.analysis,
      state: !storage ? unread : storage.running ? 'Analisando…' : disk ? `${formatSize(disk.free)} livres` : 'Sem análise' },
    { id: 'automations', label: 'Automações', icon: 'automations', on: !!automations?.enabled && rules > 0,
      state: !automations ? unread : !automations.enabled ? 'Desligadas' : !rules ? 'Nenhuma ligada' : rules === 1 ? '1 regra ligada' : `${rules} regras ligadas` },
    { id: 'games', label: 'Jogos', icon: 'games', on: false, state: 'Abrir biblioteca' },
  ] as const;
}
