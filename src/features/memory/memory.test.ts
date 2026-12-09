import assert from 'node:assert/strict';
import test from 'node:test';
import { navigation } from '../../components/layout/navigation.ts';
import { createMemoryApi, memoryErrorMessage } from './api.ts';
import { activityContexts, contextCounts } from './contexts.ts';
import { formatDuration, historyForDay, localDay } from './time.ts';
import type { HistoryCursor, HistoryRecord } from './types.ts';

test('a memória entra após dispositivos no dock', () => {
  assert.deepEqual(navigation.map(item => item.id), ['overview', 'devices', 'memory', 'games', 'automations', 'guides', 'settings']);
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

test('coletores enviam aceite por categoria e operam sobre identificadores e seleção nativa', async () => {
  const calls: [string, unknown][] = [];
  const api = createMemoryApi(async <T>(command: string, args?: unknown): Promise<T> => {
    calls.push([command, args]);
    return {} as T;
  });
  await api.setCollector('applications', true, 1);
  await api.setCollector('files', false, 1);
  await api.watchedFolders();
  await api.chooseFolder('downloads');
  await api.revokeFolder('folder-id');
  await api.recordLocation('record-id');
  assert.deepEqual(calls, [
    ['memory_set_collector', { kind: 'applications', enabled: true, accepted: true, consentVersion: 1 }],
    ['memory_set_collector', { kind: 'files', enabled: false, accepted: false, consentVersion: 1 }],
    ['memory_watched_folders', undefined],
    ['memory_choose_folder', { kind: 'downloads' }],
    ['memory_revoke_folder', { folderId: 'folder-id' }],
    ['memory_record_location', { recordId: 'record-id' }],
  ]);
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
