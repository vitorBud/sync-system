import assert from 'node:assert/strict';
import test from 'node:test';
import type { Copy, Phase, Title, Trip } from './api.ts';
import { achievementsText, durationText, everything, factText, matching, ordered, shelfNotices, steamRefreshedText, tripSteps } from './text.ts';

const copy = (source: Copy['source']): Copy => ({ id: source + ':1', name: 'Jogo', source, sizeBytes: null, sizeMeasuredAtUtcMs: null, measurable: false, apart: false, running: false });
const title = (name: string, change: Partial<Title> = {}): Title => ({ key: name, name, favorite: false, cover: null, copies: [copy('steam')], elsewhere: [],
  collections: [], sizeBytes: null, measured: null, steam: null, lastActivity: null, ...change });
const names = (titles: readonly Title[]) => titles.map(item => item.name);

test('plataforma e computador filtram a mesma cópia', () => {
  const both = title('Celeste', { copies: [copy('steam')], elsewhere: [{ fingerprint: 'pc', source: 'epic', sizeBytes: null }] });
  const find = (change: object) => names(matching([both, title('Ação Total')], { ...everything, ...change }));
  assert.deepEqual(find({ source: 'epic', place: 'pc' }), ['Celeste']);
  assert.deepEqual(find({ source: 'epic', place: 'here' }), []);
  assert.deepEqual(find({ place: 'here' }), ['Celeste', 'Ação Total']);
  assert.deepEqual(find({ query: 'acao' }), ['Ação Total']);
  assert.deepEqual(find({ query: 'celeste epic' }), ['Celeste']);
  assert.deepEqual(find({ collection: 'c1' }), []);
});

test('quem não tem o dado vai para o fim e não vira zero', () => {
  const unknown = title('A');
  const some = title('B', { steam: { minutes: 90, lastPlayedUtcMs: null, achieved: null, achievements: null } });
  const zero = title('C', { steam: { minutes: 0, lastPlayedUtcMs: null, achieved: 0, achievements: 0 } });
  assert.deepEqual(names(ordered([unknown, some, zero], 'steam')), ['B', 'C', 'A']);
  assert.equal(factText(unknown, 'steam'), 'Sem horas da Steam');
  assert.equal(factText(some, 'steam'), '1 h 30 min na Steam');
  assert.equal(factText(some, 'measured'), 'Sem tempo medido');
  assert.equal(factText(unknown, 'size'), 'Espaço não informado');
  assert.equal(achievementsText(some.steam!), 'Ainda não consultadas');
  assert.equal(achievementsText(zero.steam!), 'Este jogo não tem');
  assert.equal(durationText(20), 'menos de 1 min');
  assert.equal(durationText(7200), '2 h');
});

test('uma plataforma que falhou não parece vazia', () => {
  const notices = shelfNotices([{ source: 'epic', games: 0, unread: 0, failed: true }, { source: 'gog', games: 2, unread: 1, failed: false }, { source: 'steam', games: 0, unread: 0, failed: false }]);
  assert.equal(notices.length, 2);
  assert.match(notices[0], /Epic Games: não foi possível ler/);
  assert.match(notices[1], /1 item não pôde ser lido/);
  assert.match(steamRefreshedText(3), /Faltam as conquistas de 3 jogos/);
});

test('cada fase só é confirmada com a própria evidência', () => {
  const trip = (phase: Phase, change: Partial<Trip> = {}): Trip => ({ id: '1', fingerprint: 'pc', phase, via: null, wokenAtUtcMs: null, answeredAtUtcMs: null, deadlineUtcMs: null, message: null, ...change });
  const states = (value: Trip) => tripSteps(value, 'PC').map(step => step.state).join();
  const woken = { via: 'bridge' as const, wokenAtUtcMs: 1_700_000_000_000 };
  assert.equal(states(trip('checking')), 'now,next,next,next');
  assert.equal(states(trip('ready', { answeredAtUtcMs: 1 })), 'done,skipped,done,now');
  assert.equal(states(trip('waking')), 'failed,now,next,next');
  assert.equal(states(trip('waiting', woken)), 'failed,sent,now,next');
  assert.equal(states(trip('silent', woken)), 'failed,sent,failed,skipped');
  assert.equal(states(trip('unwakeable', { message: 'Sem Wake-on-LAN.' })), 'failed,failed,skipped,skipped');
  assert.equal(states(trip('cancelled')), 'skipped,skipped,skipped,skipped');
  assert.equal(states(trip('cancelled', woken)), 'failed,sent,skipped,skipped');
  const wake = tripSteps(trip('waiting', woken), 'PC')[1].detail;
  assert.match(wake, /Bridge/);
  assert.match(wake, /não confirma que ele ligou/);
  assert.equal(tripSteps(trip('unwakeable', { message: 'Sem Wake-on-LAN.' }), 'PC')[1].detail, 'Sem Wake-on-LAN.');
  assert.doesNotMatch(tripSteps(trip('silent', woken), 'PC')[2].detail, /desligado/);
});
