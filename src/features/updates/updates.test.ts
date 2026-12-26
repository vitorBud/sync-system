import assert from 'node:assert/strict';
import { test } from 'node:test';
import { notesOf } from '../../../scripts/notes.mjs';
import { createUpdates, noteLines, problemOf, type Progress, type Release } from './updates.ts';

const release = (version: string, run: Release['downloadAndInstall'] = async () => {}): Release => ({ version, body: `- Notas da ${version}`, downloadAndInstall: run });
const never = async () => { throw new Error('não deveria reiniciar'); };

test('a verificação automática mostra a versão nova e fica em silêncio quando falha', async () => {
  let answer: () => Promise<Release | null> = async () => { throw new Error('error sending request'); };
  const updates = createUpdates({ check: () => answer(), restart: never });
  await updates.look();
  assert.deepEqual([updates.read().phase, updates.read().checkFailed, updates.read().version], ['idle', false, '']);
  answer = async () => release('1.1.0');
  await updates.look();
  assert.deepEqual([updates.read().version, updates.read().notes, updates.read().latest], ['1.1.0', '- Notas da 1.1.0', false]);
});

test('a verificação pedida diz que está em dia ou que falhou', async () => {
  let fail = false;
  const updates = createUpdates({ check: async () => { if (fail) throw new Error('timeout'); return null; }, restart: never });
  await updates.look(true);
  assert.equal(updates.read().latest, true);
  fail = true;
  await updates.look(true);
  assert.deepEqual([updates.read().latest, updates.read().checkFailed, updates.read().phase], [false, true, 'idle']);
});

test('instala com andamento e só reinicia quando a pessoa pede', async () => {
  const seen: string[] = [];
  let restarted = 0;
  let remembered = '';
  const updates = createUpdates({
    check: async () => release('1.1.0', async onEvent => {
      assert.equal(remembered, '1.1.0');
      const events: Progress[] = [{ event: 'Started', data: { contentLength: 200 } }, { event: 'Progress', data: { chunkLength: 50 } },
        { event: 'Progress', data: { chunkLength: 150 } }, { event: 'Finished' }];
      events.forEach(onEvent);
    }),
    restart: async () => { restarted++; }, remember: version => { remembered = version; },
  });
  await updates.look();
  updates.subscribe(() => seen.push(`${updates.read().phase} ${updates.read().progress}`));
  await updates.reopen();
  await updates.install();
  assert.deepEqual([...new Set(seen)], ['downloading null', 'downloading 25', 'downloading 100', 'installing null', 'ready null']);
  assert.equal(restarted, 0);
  await updates.look();
  await updates.install();
  assert.equal(updates.read().phase, 'ready');
  await updates.reopen();
  assert.equal(restarted, 1);
});

test('uma falha guarda a versão encontrada, e a nova tentativa confere de novo', async () => {
  let checks = 0;
  let broken = true;
  const updates = createUpdates({
    check: async () => release(`1.1.${checks++}`, async () => { if (broken) throw new Error('error sending request for url'); }), restart: never,
  });
  await updates.look();
  await updates.install();
  assert.deepEqual([updates.read().phase, updates.read().problem, updates.read().version], ['idle', 'offline', '1.1.0']);
  broken = false;
  await updates.install();
  assert.deepEqual([updates.read().phase, updates.read().problem, updates.read().version, checks], ['ready', null, '1.1.1', 2]);
});

test('uma versão retirada depois de encontrada não é instalada', async () => {
  let time = 0;
  let found: Release | null = release('1.1.0', async () => assert.fail('versão retirada'));
  const updates = createUpdates({ check: async () => found, restart: never, now: () => time });
  await updates.look();
  time = 2 * 60 * 60_000;
  found = null;
  await updates.install();
  assert.deepEqual([updates.read().phase, updates.read().version, updates.read().latest], ['idle', '', true]);
});

test('dois pedidos ao mesmo tempo instalam uma vez só', async () => {
  let installs = 0;
  const updates = createUpdates({ check: async () => release('1.1.0', async () => { installs++; await new Promise(done => setTimeout(done, 5)); }), restart: never });
  await updates.look();
  await Promise.all([updates.install(), updates.install(), updates.look(true)]);
  assert.equal(installs, 1);
});

test('cada falha tem um motivo que a pessoa pode resolver', () => {
  assert.equal(problemOf('The signature verification failed'), 'signature');
  assert.equal(problemOf('Read-only file system (os error 30)'), 'place');
  assert.equal(problemOf('No space left on device (os error 28)'), 'space');
  assert.equal(problemOf('error sending request for url (https://…)'), 'offline');
  assert.equal(problemOf(undefined), 'unknown');
});

test('as notas viram texto, sem HTML, links ou tamanho sem fim', () => {
  assert.deepEqual(noteLines('## Novidades\n\n- **Idioma:** veja [aqui](https://exemplo.com)\n---\n<img src=x>'), [
    { kind: 'title', text: 'Novidades' }, { kind: 'item', text: 'Idioma: veja aqui' }, { kind: 'text', text: '<img src=x>' },
  ]);
  assert.equal(noteLines('- linha\n'.repeat(500)).length, 80);
});

test('as notas publicadas são só as da versão', () => {
  const changelog = '# Changelog\n\n## Não publicado\n\n- futuro\n\n## 1.10.0 · Nome · 01/01/2027\n\n- um\n- dois\n\n## 1.1.0\n\n- antigo\n';
  assert.equal(notesOf(changelog, '1.10.0'), '- um\n- dois');
  assert.equal(notesOf(changelog, '1.1.0'), '- antigo');
  assert.equal(notesOf(changelog, '1.1'), '');
});
