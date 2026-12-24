import assert from 'node:assert/strict';
import test from 'node:test';
import { databaseText, formatSpan, processText, timingText } from './usageText.ts';

test('durações usam a unidade mais fácil de ler', () => {
  assert.deepEqual([0, 999, 1500, 59_999, 60_000, 3_725_000].map(formatSpan),
    ['0 ms', '999 ms', '1,5 s', '60 s', '1 min', '1 h 2 min']);
});

test('o banco mostra contagens, espaço vago e cópias', () => {
  const memory = databaseText({ name: 'memory', bytes: 3 * 1024 * 1024, freeBytes: 1024, copiesBytes: 0, large: false,
    rows: { events: 1200, sessions: 0 } });
  assert.equal(memory.title, 'Memória · 3 MiB');
  assert.equal(memory.detail, '1.200 eventos · 1 KiB sem uso');
  assert.equal(databaseText({ name: 'activity', bytes: 0, freeBytes: 0, copiesBytes: 0, large: false, rows: {} }).detail, 'Nenhum registro');
});

test('o que não foi medido não aparece como zero', () => {
  const text = processText({ version: '', system: '', architecture: '', uptimeSecs: 60, cpuPercent: null, cpuSecs: null,
    memoryBytes: null, paired: 2, responding: 1, databases: [], timings: [] }).join('\n');
  assert.equal(text.match(/não medid[oa]/g)?.length, 3);
  assert.match(text, /1 de 2 respondendo/);
  assert.match(timingText({ name: 'sync', count: 1, lastMs: 20, averageMs: 20, longestMs: 20 }).detail, /1 vez$/);
});
