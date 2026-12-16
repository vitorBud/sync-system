import type { IconName } from '../../components/layout/Icon';
import type { GameEntry } from '../games/api';
import type { Peer } from '../connect/api';
import type { ActivityContext } from './contexts';
import type { IndexEntity, IndexKind } from './indexTypes';
import type { GitCommit, HistoryRecord, Project } from './types';

export const mapCategories = [
  { id: 'projects', label: 'Projetos', icon: 'branch', color: '#c4a5ff' },
  { id: 'files', label: 'Arquivos', icon: 'file', color: '#8fc9ff' },
  { id: 'apps', label: 'Aplicativos', icon: 'devices', color: '#a6aaff' },
  { id: 'activity', label: 'Atividades', icon: 'timeline', color: '#91d4d3' },
  { id: 'devices', label: 'Dispositivos', icon: 'map', color: '#b6bffb' },
  { id: 'games', label: 'Jogos', icon: 'games', color: '#dfa7de' },
] as const satisfies readonly { id: string; label: string; icon: IconName; color: string }[];
export type MapCategory = typeof mapCategories[number]['id'];

export const relationLabels = {
  group: 'Agrupado por categoria',
  confirmed: 'Relação confirmada',
  suggested: 'Associação sugerida',
  original: 'Registro original',
} as const;
type Relation = keyof typeof relationLabels;
type Entry = { id: string; label: string; icon: IconName; relation: Relation };
export type MapNode = Entry & (
  | { kind: 'project'; project: Project }
  | { kind: 'group'; children: MapNode[]; description: string }
  | { kind: 'app'; records: HistoryRecord[]; children: MapNode[] }
  | { kind: 'context'; context: ActivityContext; children: MapNode[] }
  | { kind: 'record'; record: HistoryRecord }
  | { kind: 'commit'; commit: GitCommit }
  | { kind: 'device'; local: boolean; identifier?: string; deviceName?: string }
  | { kind: 'sharedDevice'; peer: Peer }
  | { kind: 'game'; game: GameEntry }
  | { kind: 'indexed'; entity: IndexEntity }
);

export function recordNode(record: HistoryRecord, relation: Relation = 'original'): MapNode {
  const icon = record.source === 'filesystem' ? 'file' : record.category === 'git' ? 'branch'
    : record.category === 'app' ? 'devices' : 'timeline';
  return { id: record.kind + ':' + record.id, kind: 'record', label: record.title || 'Atividade registrada', icon, relation, record };
}

export function groupNode(id: string, label: string, icon: IconName, children: MapNode[], description: string,
  relation: Relation = 'group'): MapNode {
  return { id, label, icon, children, description, relation, kind: 'group' };
}

export function projectNode(project: Project): MapNode {
  return { id: 'project:' + project.id, label: project.name, kind: 'project', icon: 'branch', relation: 'group', project };
}

export function indexedNode(entity: IndexEntity, relation: Relation = 'group'): MapNode {
  const icon = entity.kind === 'files' ? 'file' : entity.kind === 'games' ? 'games' : 'devices';
  return { id: 'index:' + entity.id, kind: 'indexed', label: entity.name, icon, relation, entity };
}

export function categoryForIndex(kind: IndexKind): MapCategory {
  return { files: 'files', applications: 'apps', device: 'devices', games: 'games' }[kind] as MapCategory;
}

export function findNodePath(nodes: MapNode[], id: string): string[] | undefined {
  for (const node of nodes) {
    if (node.id === id) return [id];
    if (!('children' in node)) continue;
    const path = findNodePath(node.children, id);
    if (path) return [node.id, ...path];
  }
}

export function findRecordPath(nodes: MapNode[], record: HistoryRecord): string[] | undefined {
  return findNodePath(nodes, record.kind + ':' + record.id);
}

export function applicationNodes(records: HistoryRecord[]) {
  const apps = new Map<string, HistoryRecord[]>();
  for (const record of records) {
    if (record.kind !== 'session' || record.category !== 'app') continue;
    // A title is not a global application identifier. Keep different devices separate.
    const key = JSON.stringify([record.deviceId, record.title]);
    const sessions = apps.get(key) ?? [];
    sessions.push(record);
    apps.set(key, sessions);
  }
  return [...apps.entries()].map(([key, sessions]): MapNode => ({
    id: 'app:' + key, label: sessions[0].title ?? 'Aplicativo sem nome', kind: 'app', icon: 'devices',
    relation: 'group', records: sessions, children: sessions.map(record => recordNode(record)),
  }));
}

export function contextNode(context: ActivityContext): MapNode {
  return {
    id: 'context:' + context.id, label: context.title, icon: 'timeline', kind: 'context', context,
    relation: context.confidence === 'unassigned' ? 'group' : context.confidence,
    children: context.entries.map(({ record, suggested }) => recordNode(record,
      suggested ? 'suggested' : context.projectId && record.projectId === context.projectId ? 'confirmed' : 'original')),
  };
}

export function categoryForRecord(record: HistoryRecord): MapCategory {
  if (record.category === 'file' || record.category === 'download') return 'files';
  return record.category === 'app' ? 'apps' : 'activity';
}
