import { readRemoteComputers } from '../controls/api';
import { readLocalSetup } from '../overview/LocalSetup';
import { connectApi } from '../connect/api';
import { native } from '../../platform/window';
import { memoryApi } from './api';
import { activityContexts } from './contexts';
import { applicationNodes, contextNode, groupNode, indexedNode, projectNode, recordNode, type MapCategory, type MapNode } from './neuralMapModel';
import type { IndexKind } from './indexTypes';
import { historyForDay, localDay } from './time';
import type { MemoryFilter } from './types';

export type MapBranch = { nodes: MapNode[]; note?: string };
type RecordCategory = MemoryFilter['category'];

function recent(category: RecordCategory = null, projectId: string | null = null) {
  return memoryApi.search(historyForDay(localDay(), null, 30), { term: '', category, projectId, newestFirst: true });
}

const indexedCategories: Partial<Record<MapCategory, { kind: IndexKind; name: string }>> = {
  files: { kind: 'files', name: 'Arquivos indexados' },
  apps: { kind: 'applications', name: 'Aplicativos instalados' },
  devices: { kind: 'device', name: 'Informações locais' },
  games: { kind: 'games', name: 'Biblioteca indexada' },
};

export async function loadMapBranch(category: MapCategory, historyAvailable: boolean): Promise<MapBranch> {
  const indexed = indexedCategories[category];
  const [history, catalog] = await Promise.allSettled([
    existingBranch(category, historyAvailable),
    indexed && historyAvailable ? memoryApi.indexSearch({ kind: indexed.kind, limit: 24 }) : undefined,
  ]);
  const fallback = history.status === 'fulfilled' ? history.value : undefined;
  const indexedPage = catalog.status === 'fulfilled' ? catalog.value : undefined;
  const entries = indexedPage?.entities ?? [];
  if (!indexed || entries.length === 0) {
    if (history.status === 'rejected') throw history.reason;
    return history.value;
  }
  const indexNode = groupNode('index-' + indexed.kind, indexed.name, entries[0].kind === 'files' ? 'file' : 'devices',
    entries.map(item => indexedNode(item)), indexedPage?.nextOffset !== null
      ? 'Há mais resultados no índice pessoal.' : 'Metadados de fontes autorizadas.');
  return { nodes: [indexNode, ...(fallback?.nodes ?? [])],
    note: (indexed.kind !== 'games' ? fallback?.note : undefined)
      ?? (history.status === 'rejected' ? 'O histórico ou cadastro está temporariamente indisponível.' : undefined) };
}

async function existingBranch(category: MapCategory, historyAvailable: boolean): Promise<MapBranch> {
  if (category === 'devices') {
    const setup = readLocalSetup();
    const nodes: Extract<MapNode, { kind: 'device' }>[] = [{ id: 'this-device', label: setup?.label ?? 'Este computador', kind: 'device',
      icon: 'devices', relation: 'group', local: true }];
    if (!native) return { nodes, note: 'Cadastros de dispositivos disponíveis no aplicativo desktop.' };
    const [identity, remote, connect] = await Promise.allSettled([
      historyAvailable ? memoryApi.identity() : Promise.resolve(undefined), readRemoteComputers(),
      connectApi.status(),
    ]);
    if (identity.status === 'fulfilled') nodes[0] = { ...nodes[0], identifier: identity.value?.id };
    const peers: MapNode[] = connect.status === 'fulfilled' ? connect.value.peers.map((peer, index) => ({
      id: 'connect:' + peer.fingerprint, label: `Connect ${index + 1}`, kind: 'sharedDevice', icon: 'devices', relation: 'confirmed', peer,
    })) : [];
    if (remote.status === 'rejected') return { nodes: [...nodes, ...peers], note: 'Cadastros de outros computadores indisponíveis.' };
    for (const computer of remote.value.settings.computers) {
      if (computer.id !== remote.value.localId) nodes.push({ id: 'device:' + computer.id, label: `RustDesk ${nodes.length}`,
        kind: 'device', icon: 'devices', relation: 'group', local: false, identifier: computer.id, deviceName: computer.name });
    }
    return { nodes: [...nodes, ...peers] };
  }
  if (category === 'games') {
    if (!native) return { nodes: [], note: 'Biblioteca disponível no aplicativo desktop.' };
    return { nodes: [], note: 'Autorize a Biblioteca em Fontes e privacidade para consultar jogos na Memória.' };
  }
  if (!historyAvailable) return { nodes: [], note: 'A fonte local da Memória está indisponível.' };
  if (category === 'projects') {
    const projects = await memoryApi.projects();
    return { nodes: projects.map(projectNode) };
  }
  if (category === 'files') {
    const queries = await Promise.allSettled([recent('file'), recent('download')]);
    const groups = [
      { id: 'file', label: 'Alterações em arquivos' },
      { id: 'download', label: 'Downloads' },
    ];
    const nodes = groups.flatMap(({ id, label }, index) => {
      const result = queries[index];
      if (result.status === 'rejected') return [];
      const records = result.value.records;
      if (!records.length) return [];
      return [groupNode(id, label, 'file', records.map(record => recordNode(record)), result.value.nextCursor
        ? 'Parte dos registros dos últimos 30 dias. Use Explorar para consultar mais.' : 'Registros dos últimos 30 dias.')];
    });
    return { nodes, note: queries.some(result => result.status === 'rejected')
      ? 'Uma ou mais fontes de arquivos estão temporariamente indisponíveis.' : undefined };
  }
  const page = await recent(category === 'apps' ? 'app' : null);
  return {
    nodes: category === 'apps' ? applicationNodes(page.records) : activityContexts(page.records, !page.nextCursor).map(contextNode),
    note: page.nextCursor ? 'Parte dos registros dos últimos 30 dias. Use Explorar para consultar mais.' : undefined,
  };
}

export async function loadProjectBranch(projectId: string, gitEnabled: boolean): Promise<MapBranch> {
  const [fileResult, gitResult, indexResult, activity] = await Promise.allSettled([
    recent('file', projectId),
    gitEnabled ? memoryApi.projectGit(projectId, false) : Promise.resolve(undefined),
    memoryApi.indexSearch({ kind: 'files', projectId, limit: 24 }),
    recent(null, projectId),
  ]);
  const nodes: MapNode[] = [];
  if (indexResult.status === 'fulfilled' && indexResult.value?.entities.length) {
    nodes.push(groupNode('indexed-project-files', 'Arquivos indexados', 'file',
      indexResult.value.entities.map(item => indexedNode(item, 'confirmed')),
      'Pertencimento à pasta autorizada do projeto.', 'confirmed'));
  }
  if (fileResult.status === 'fulfilled' && fileResult.value.records.length) {
    nodes.push(groupNode('project-files', 'Arquivos associados', 'file',
      fileResult.value.records.map(record => recordNode(record, 'confirmed')), fileResult.value.nextCursor
        ? 'Arquivos registrados nos últimos 30 dias. Use Explorar para consultar mais.' : 'Arquivos registrados nos últimos 30 dias.', 'confirmed'));
  }
  if (gitResult.status === 'fulfilled' && gitResult.value) {
    const git = gitResult.value;
    const commits: MapNode[] = git.commits.map(commit => ({
      id: 'commit:' + commit.hash, label: commit.subject || commit.hash.slice(0, 10),
      icon: 'branch', kind: 'commit', relation: 'confirmed', commit,
    }));
    const refs = git.branch ? [groupNode('git-branch:' + git.branch, git.branch, 'branch', commits,
      'Branch local identificada pelo Git.', 'confirmed')] : commits;
    nodes.push(groupNode('project-git', 'Git', 'branch', refs, git.branch
      ? `Branch ${git.branch} · ${commits.length} commits consultados`
      : `${commits.length} commits consultados · ${git.state === 'ready' ? 'Referência sem branch' : 'Leitura limitada'}`,
      git.state === 'ready' ? 'confirmed' : 'group'));
  }
  if (activity.status === 'fulfilled' && activity.value.records.length) {
    nodes.push(groupNode('project-contexts', 'Contextos e atividades', 'timeline',
      activityContexts(activity.value.records, !activity.value.nextCursor).map(contextNode),
      'Registros associados diretamente a este projeto.', 'confirmed'));
  }
  return { nodes, note: fileResult.status === 'rejected' || gitResult.status === 'rejected'
    ? 'Parte das informações do projeto está indisponível. Confira as fontes e autorizações.'
    : undefined };
}
