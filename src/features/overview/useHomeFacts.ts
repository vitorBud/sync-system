import { useEffect, useState } from 'react';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { automationsApi, type Overview as Automations } from '../automations/api';
import { clipboardApi, type Overview as Clipboard } from '../clipboard/api';
import { formatSize } from '../connect/transferText';
import { memoryApi } from '../memory/api';
import type { MemoryStatus } from '../memory/types';
import { storageApi, type Overview as Storage, type StoragePeer } from '../storage/api';

export type HomeFacts = { automations?: Automations; clipboard?: Clipboard; memory?: MemoryStatus; storage?: Storage; storagePeers?: StoragePeer[] };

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
    const loadStorage = () => { storage(); storagePeers(); };
    const loadPeers = () => { clipboard(); storagePeers(); };
    const loadAll = () => { automations(); memory(); loadStorage(); clipboard(); };
    loadAll();
    const stops = [
      onBackendChange(['automations:changed'], automations), onBackendChange(['clipboard:changed'], clipboard),
      onBackendChange(['storage:changed'], loadStorage), onBackendChange(['connect:changed'], loadPeers),
    ];
    window.addEventListener('focus', loadAll);
    return () => { active = false; stops.forEach(stop => stop()); window.removeEventListener('focus', loadAll); };
  }, []);
  return facts;
}

const unread = 'Estado não lido';

export function moduleStates({ automations, clipboard, memory, storage }: HomeFacts) {
  const rules = automations?.rules.filter(rule => rule.enabled).length ?? 0;
  const disk = storage?.disks.find(space => space.system) ?? storage?.disks[0];
  return [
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
