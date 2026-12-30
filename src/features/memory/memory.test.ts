import assert from 'node:assert/strict';
import test from 'node:test';
import { navigation } from '../../components/layout/navigation.ts';
import { sharedText, skippedTotal, skipText } from './folderText.ts';
import type { Folder } from './indexTypes.ts';
import { createMemoryApi, memoryErrorMessage } from './api.ts';
import { activityContexts, contextCounts, keepContextIds } from './contexts.ts';
import { matchRange, normalizeTerm } from './searchText.ts';
import { partialReading, pendingSummary, pendingWork } from './worktreeText.ts';
import { applicationNodes, categoryForRecord, contextNode, findRecordPath, groupNode, recordNode } from './neuralMapModel.ts';
import { formatDuration, historyForDay, localDay } from './time.ts';
import { timelineWheelStep } from './timelineWheel.ts';
import type { HistoryCursor, HistoryRecord } from './types.ts';

test('o menu junta o que é entre computadores antes do que é só deste', () => {
  assert.deepEqual(navigation.map(item => item.id), ['overview', 'devices', 'clipboard', 'workspace', 'memory', 'storage', 'games', 'automations', 'guides', 'settings']);
});

test('dias locais navegam por viradas de mês e ano', () => {
  const previous = localDay(new Date(2026, 0, 1, 16), -1);
  const next = localDay(previous, 1);
  assert.deepEqual([previous.getFullYear(), previous.getMonth(), previous.getDate(), previous.getHours()], [2025, 11, 31, 0]);
  assert.deepEqual([next.getFullYear(), next.getMonth(), next.getDate(), next.getHours()], [2026, 0, 1, 0]);
  assert.equal(localDay(new Date(2028, 1, 28), 1).getDate(), 29);
});

test('consulta de dia local respeita dias de 23 e 25 horas no horário de verão', () => {
  const zone = process.env.TZ;
  process.env.TZ = 'America/New_York';
  try {
    const short = historyForDay(new Date(2026, 2, 8, 12));
    const long = historyForDay(new Date(2026, 10, 1, 12));
    const hour = 60 * 60 * 1000;
    assert.equal(short.toUtcMs - short.fromUtcMs, 23 * hour);
    assert.equal(long.toUtcMs - long.fromUtcMs, 25 * hour);
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

test('contratos IPC enviam consulta, aceite explícito e retenção ilimitada', async () => {
  const calls: [string, unknown][] = [];
  const api = createMemoryApi(async <T>(command: string, args?: unknown): Promise<T> => {
    calls.push([command, args]);
    return {} as T;
  });
  const cursor: HistoryCursor = { id: 'test-id', kind: 'session', startedAtUtcMs: 1 };
  const query = historyForDay(new Date(2026, 11, 7), cursor);
  await api.history(query);
  await api.enable(1);
  await api.disable();
  await api.setPaused(true);
  await api.setPaused(false);
  await api.setRetention({ mode: 'unlimited' });
  await api.clearHistory(true);
  assert.deepEqual(calls, [
    ['memory_history', { query }], ['memory_enable', { accepted: true, consentVersion: 1 }],
    ['memory_disable', undefined], ['memory_set_paused', { paused: true }],
    ['memory_set_paused', { paused: false }], ['memory_set_retention', { retention: { mode: 'unlimited' } }],
    ['memory_clear_history', { confirmed: true }],
  ]);
});

test('erros desconhecidos não exibem caminhos ou dados retornados pelo backend', () => {
  assert.equal(memoryErrorMessage('/private/user/config.db', 'Falha local'), 'Falha local');
  assert.match(memoryErrorMessage({ code: 'unsupportedSchema' }, 'Falha local'), /mais recente/);
});

test('índice pessoal escolhe o escopo no backend e revela por identificador', async () => {
  const calls: [string, unknown][] = [];
  const api = createMemoryApi(async <T>(command: string, args?: unknown): Promise<T> => {
    calls.push([command, args]);
    return {} as T;
  });
  const query = { term: 'pdf', offset: 12, limit: 12, kind: 'files' } as const;
  await api.authorizeIndex('games');
  await api.indexSearch(query);
  await api.indexDetail('entity-id');
  await api.revealIndexedFile('entity-id');
  await api.indexAction('source-id', 'revoke');
  assert.deepEqual(calls, [
    ['memory_index_authorize', { kind: 'games', accepted: true, consentVersion: 1 }],
    ['memory_index_search', { query }],
    ['memory_index_detail', { entityId: 'entity-id' }],
    ['memory_index_reveal', { entityId: 'entity-id' }],
    ['memory_index_action', { sourceId: 'source-id', action: 'revoke' }],
  ]);
});

test('coletores enviam aceite por categoria e operam sobre identificadores e seleção nativa', async () => {
  const calls: [string, unknown][] = [];
  const api = createMemoryApi(async <T>(command: string, args?: unknown): Promise<T> => {
    calls.push([command, args]);
    return {} as T;
  });
  await api.setCollector('applications', true, 1);
  await api.setCollector('applications', false, 1);
  await api.folders();
  await api.chooseFolder(['search'], false);
  await api.setFolderUse('folder-id', 'history', true);
  await api.setFolderUse('folder-id', 'search', false);
  await api.removeFolder('folder-id');
  await api.recordLocation('record-id');
  assert.deepEqual(calls, [
    ['memory_set_collector', { kind: 'applications', enabled: true, accepted: true, consentVersion: 1 }],
    ['memory_set_collector', { kind: 'applications', enabled: false, accepted: false, consentVersion: 1 }],
    ['memory_folders', undefined],
    ['memory_choose_folder', { uses: ['search'], otherDisk: false, accepted: true, consentVersion: 1 }],
    ['memory_set_folder_use', { folderId: 'folder-id', folderUse: 'history', enabled: true, accepted: true, consentVersion: 1 }],
    ['memory_set_folder_use', { folderId: 'folder-id', folderUse: 'search', enabled: false, accepted: false, consentVersion: 1 }],
    ['memory_remove_folder', { folderId: 'folder-id' }],
    ['memory_record_location', { recordId: 'record-id' }],
  ]);
});

test('uma pasta explica o que ficou fora e só compartilha com a busca ligada', () => {
  const folder: Folder = { id: 'f', path: '/x', label: 'x', otherDisk: false, history: true, downloads: false, search: null, problem: null,
    skipped: [{ reason: 'hidden', total: 1, examples: ['.git'] }, { reason: 'generated', total: 3, examples: [] }, { reason: 'limit', total: 1, examples: [] }] };
  assert.equal(skippedTotal(folder), 4);
  assert.equal(skipText('hidden', 1), '1 pasta oculta');
  assert.match(skipText('limit', 1), /50 mil/);
  assert.match(sharedText(folder, 2), /Ligue a busca/);
  const search = { id: 's', kind: 'files', label: 'x', root: '/x', state: 'ready', scanned: 2, updatedAtUtcMs: null } as const;
  assert.equal(sharedText({ ...folder, search }, 0), 'Não compartilhada.');
  assert.equal(sharedText({ ...folder, search }, 1), 'Compartilhada com 1 computador.');
  for (const code of ['folderRoot', 'folderProtected', 'folderLinked', 'folderExcluded', 'folderOutsideHome', 'folderOtherDisk', 'folderNotFixed']) {
    assert.notEqual(memoryErrorMessage({ code }, 'Falha'), 'Falha');
  }
});

test('duração usa os timestamps do registro', () => {
  assert.equal(formatDuration(0, 500), 'Menos de 1 s');
  assert.equal(formatDuration(2000, 2000 + 83 * 60_000), '1 h 23 min');
});

function observation(id: string, minute: number, fields: Partial<HistoryRecord> = {}): HistoryRecord {
  return {
    id, startedAtUtcMs: minute * 60_000, kind: 'event', endedAtUtcMs: null, category: 'file',
    recordType: 'file_modified', source: 'filesystem', localDevice: true, title: 'file.ts',
    deviceId: 'local', projectId: null, projectName: null, fileKey: null, gitBranch: null,
    commitHash: null, committedAtUtcMs: null, previousGitBranch: null, ...fields,
  };
}

test('contexto usa evidências do projeto, agrupa arquivos repetidos e mantém os registros originais', () => {
  const project = { projectId: 'sync', projectName: 'SYNC', fileKey: 'file-1' };
  const input = [
    observation('first', 10, project),
    observation('app', 12, { kind: 'session', title: 'Codex', category: 'app' }),
    observation('second', 15, project),
    observation('git', 16, { ...project, category: 'git', recordType: 'git_commit_identified', commitHash: 'abcd' }),
  ];
  const [context] = activityContexts(input);
  assert.equal(context.confidence, 'confirmed');
  assert.deepEqual(contextCounts(context), { apps: ['Codex'], files: 1, commits: 1 });
  assert.deepEqual(context.entries.map(entry => [entry.record.id, entry.suggested]), [
    ['first', false], ['app', true], ['second', false], ['git', false],
  ]);
  assert.equal(input[1].projectId, null);
});

test('sessões ambíguas, de outro dispositivo ou próximas de uma página incompleta ficam sem atribuição', () => {
  const input = [
    observation('left', 10, { projectId: 'a', projectName: 'A' }),
    observation('between', 12, { kind: 'session', category: 'app', title: 'Codex' }),
    observation('right', 14, { projectId: 'b', projectName: 'B' }),
    observation('remote', 14, { kind: 'session', category: 'app', title: 'Term', deviceId: 'other' }),
  ];
  const groups = activityContexts(input);
  for (const id of ['between', 'remote']) {
    const group = groups.find(context => context.entries.some(entry => entry.record.id === id));
    assert.equal(group?.confidence, 'unassigned');
  }
  const partial = activityContexts(input.slice(0, 2), false);
  assert.equal(partial.find(context => context.projectId === 'a')?.entries.length, 1);
});

test('agrupamento temporal remove registros repetidos e mantém a origem', () => {
  const a = observation('browser', 10, { kind: 'session', title: 'Navegador', category: 'app' });
  const b = observation('editor', 11, { kind: 'session', title: 'Editor', category: 'app' });
  const [moment] = activityContexts([a, b, { ...b }]);
  assert.equal(moment.grouping, 'time');
  assert.equal(moment.deviceId, a.deviceId);
  assert.equal(moment.projectId, null);
  assert.deepEqual(moment.entries.map(entry => entry.record.id), ['browser', 'editor']);
});

test('ações de continuidade enviam apenas identificadores e a ação permitida', async () => {
  const calls: [string, unknown][] = [];
  const api = createMemoryApi(async <T>(command: string, args?: unknown): Promise<T> => {
    calls.push([command, args]); return {} as T;
  });
  await api.chooseProject();
  await api.openProject('test-project', 'openEditor');
  await api.revealFile('test-file');
  assert.deepEqual(calls, [
    ['memory_choose_project', undefined],
    ['memory_open_project', { projectId: 'test-project', action: 'openEditor' }],
    ['memory_reveal_file', { recordId: 'test-file' }],
  ]);
});

test('o mapa preserva a distinção entre vínculo direto e associação sugerida', () => {
  const file = observation('file', 10, { projectId: 'sync', projectName: 'SYNC' });
  const session = observation('app', 12, { kind: 'session', category: 'app', title: 'Codex' });
  const [context] = activityContexts([file, session]);
  const node = contextNode(context);
  assert.equal(node.relation, 'confirmed');
  assert.equal(node.kind, 'context');
  if (node.kind === 'context') assert.deepEqual(node.children.map(child => child.relation), ['confirmed', 'suggested']);
  assert.equal(categoryForRecord(file), 'files');
  assert.equal(categoryForRecord(session), 'apps');
});

test('sessões de aplicativos homônimos em instalações diferentes ficam em ramos distintos', () => {
  const session = { kind: 'session', category: 'app', title: 'Codex' } as const;
  const nodes = applicationNodes([
    observation('first', 10, session),
    observation('second', 11, { ...session, deviceId: 'another', localDevice: false }),
    observation('third', 12, { ...session, kind: 'event' }),
  ]);
  assert.deepEqual(nodes.map(node => node.kind === 'app' && node.records.length), [1, 1]);
  assert.notEqual(nodes[0].id, nodes[1].id);
});

test('um resultado entra no ramo que contém seu registro original', () => {
  const event = observation('shared', 10);
  const session = observation('shared', 11, { kind: 'session', category: 'app' });
  const branches = [groupNode('files', 'Arquivos', 'file', [recordNode(event)], '')];
  assert.deepEqual(findRecordPath(branches, event), ['files', 'event:shared']);
  assert.equal(findRecordPath(branches, session), undefined);
  assert.equal(findRecordPath(branches, observation('older', 2)), undefined);
});

test('um contexto que cresce para trás continua sendo o mesmo', () => {
  const record = (id: string, minute: number): HistoryRecord => ({ id, kind: 'event', deviceId: 'd', projectId: 'p', projectName: 'P',
    startedAtUtcMs: minute * 60_000, endedAtUtcMs: null } as HistoryRecord);
  const before = keepContextIds([], activityContexts([record('b', 30), record('c', 35), record('z', 200)]));
  const after = keepContextIds(before, activityContexts([record('a', 25), record('b', 30), record('c', 35), record('z', 200), record('n', 400)]));
  assert.deepEqual(after.map(context => context.id), ['event:n', 'event:z', 'event:b']);
  assert.equal(after[2].entries.length, 3);
  // A separação de um contexto nunca produz dois com a mesma identidade.
  const split = keepContextIds(after, activityContexts([record('a', 25), record('c', 90)]));
  assert.equal(new Set(split.map(context => context.id)).size, split.length);
});

test('a busca ignora acentos e destaca o trecho original', () => {
  assert.equal(normalizeTerm('Relatório ÇÃO'), 'relatorio cao');
  const title = 'Meu Relatório.pdf';
  assert.equal(title.slice(...matchRange(title, 'relatorio')!), 'Relatório');
  const decomposed = 'Ação'.normalize('NFD') + ' final';
  assert.equal(decomposed.slice(...matchRange(decomposed, 'final')!), 'final');
  assert.equal(matchRange(title, ''), undefined);
  assert.equal(matchRange(title, 'nada'), undefined);
});

test('o trabalho pendente cita só o que existe', () => {
  const clean = { staged: 0, unstaged: 0, untracked: 0, removed: 0, renamed: 0, conflicted: 0, incomplete: false, ahead: null, behind: 3 };
  assert.equal(pendingWork(clean), '');
  assert.equal(pendingWork(null), '');
  assert.equal(pendingWork({ ...clean, unstaged: 1, untracked: 2, ahead: 1 }),
    '1 alteração não preparada · 2 arquivos novos · 1 commit por enviar');
  assert.equal(pendingSummary({ ...clean, unstaged: 1, untracked: 2, ahead: 1 }), '3 mudanças locais · 1 commit por enviar');
  assert.equal(partialReading(clean), '');
  assert.match(partialReading({ ...clean, incomplete: true, uncertain: 1 }), /1 arquivo tem outra data .* se mudou\.$/);
  assert.match(partialReading({ ...clean, incomplete: true }), /submódulo/);
});

test('a roda do mouse percorre a Timeline sem prender a página', () => {
  const wheel = { deltaX: 0, deltaY: 120, shiftKey: false, ctrlKey: false, metaKey: false };
  const track = (scrollLeft: number) => ({ scrollLeft, scrollWidth: 3000, clientWidth: 800 });
  const page = (scrollTop: number) => ({ scrollTop, scrollHeight: 700, clientHeight: 600 });
  assert.equal(timelineWheelStep(wheel, track(0), page(0)), 0);
  assert.equal(timelineWheelStep(wheel, track(0), page(100)), 120);
  assert.equal(timelineWheelStep(wheel, track(2200), page(100)), 0);
  const up = { ...wheel, deltaY: -120 };
  assert.equal(timelineWheelStep(up, track(500), page(100)), -120);
  assert.equal(timelineWheelStep(up, track(0), page(100)), 0);
  assert.equal(timelineWheelStep({ ...wheel, deltaX: 200 }, track(500), page(100)), 0);
  assert.equal(timelineWheelStep({ ...wheel, ctrlKey: true }, track(500), page(100)), 0);
});
