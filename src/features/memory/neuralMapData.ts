import { readRemoteComputers } from '../controls/api';
import { readGamesCatalog } from '../games/api';
import { readLocalSetup } from '../overview/LocalSetup';
import { native } from '../../platform/window';
import { memoryApi } from './api';
import { activityContexts } from './contexts';
import { applicationNodes, contextNode, groupNode, projectNode, recordNode, type MapCategory, type MapNode } from './neuralMapModel';
import { historyForDay, localDay } from './time';
import type { MemoryFilter, Project } from './types';

export type MapBranch = { nodes: MapNode[]; note?: string };
type RecordCategory = MemoryFilter['category'];

function recent(category: RecordCategory = null, projectId: string | null = null) {
  return memoryApi.search(historyForDay(localDay(), null, 30), { term: '', category, projectId, newestFirst: true });
}

export async function loadMapBranch(category: MapCategory, historyAvailable: boolean): Promise<MapBranch> {
  if (category === 'devices') {
    const setup = readLocalSetup();
    const nodes: Extract<MapNode, { kind: 'device' }>[] = [{ id: 'this-device', label: setup?.label ?? 'Este computador', kind: 'device',
      icon: 'devices', relation: 'group', local: true }];
    if (!native) return { nodes, note: 'Cadastros de dispositivos disponíveis no aplicativo desktop.' };
    const [identity, remote] = await Promise.allSettled([
      historyAvailable ? memoryApi.identity() : Promise.resolve(undefined), readRemoteComputers(),
    ]);
    if (identity.status === 'fulfilled') nodes[0] = { ...nodes[0], identifier: identity.value?.id };
    if (remote.status === 'rejected') return { nodes, note: 'Cadastros de outros computadores indisponíveis.' };
    for (const computer of remote.value.settings.computers) {
      if (computer.id !== remote.value.localId) nodes.push({ id: 'device:' + computer.id, label: computer.name,
        kind: 'device', icon: 'devices', relation: 'group', local: false, identifier: computer.id });
    }
    return { nodes };
  }
  if (category === 'games') {
    if (!native) return { nodes: [], note: 'Biblioteca disponível no aplicativo desktop.' };
    const { games } = await readGamesCatalog();
    return { nodes: games.map(game => ({ id: 'game:' + game.id, label: game.name, kind: 'game',
      icon: 'games', relation: 'group', game })) };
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

export async function loadProjectBranch(project: Project): Promise<MapBranch> {
  const [fileResult, gitResult] = await Promise.allSettled([
    recent('file', project.id),
    project.gitEnabled ? memoryApi.projectGit(project.id) : Promise.resolve(undefined),
  ]);
  const nodes: MapNode[] = [];
  if (fileResult.status === 'fulfilled' && fileResult.value.records.length) {
    nodes.push(groupNode('project-files', 'Arquivos associados', 'file',
      fileResult.value.records.map(record => recordNode(record, 'confirmed')), fileResult.value.nextCursor
        ? 'Arquivos registrados nos últimos 30 dias. Use Explorar para consultar mais.' : 'Arquivos registrados nos últimos 30 dias.', 'confirmed'));
  }
  if (gitResult.status === 'fulfilled' && gitResult.value) {
    const git = gitResult.value;
    nodes.push(groupNode('project-git', 'Git', 'branch', git.commits.map(commit => ({
      id: 'commit:' + commit.hash, label: commit.subject || commit.hash.slice(0, 10),
      icon: 'branch', kind: 'commit', relation: 'confirmed', commit,
    })), git.branch ? `Branch ${git.branch} · ${git.commits.length} commits consultados`
      : `${git.commits.length} commits consultados · ${git.state === 'ready' ? 'Referência sem branch' : 'Leitura limitada'}`, 'confirmed'));
  }
  return { nodes, note: fileResult.status === 'rejected' || gitResult.status === 'rejected'
    ? 'Parte das informações do projeto está indisponível. Confira as fontes e autorizações.'
    : undefined };
}
