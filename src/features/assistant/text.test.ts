import assert from 'node:assert/strict';
import test from 'node:test';
import type { Message, Source } from './api.ts';
import { countdown, decisionText, doneText, originText } from './text.ts';
import { groupTurns, sourcesByName } from './turns.ts';

const source = (change: Partial<Source>): Source => ({
  name: 'f1', title: 'a.txt', computer: null, announced: false, atUtcMs: 5, copiedAtUtcMs: null, live: false,
  target: { kind: 'indexedFile', id: 'x' }, ...change,
});

test('a origem separa leitura na hora, registro e cópia', () => {
  const say = (change: Partial<Source>) => originText(source(change), value => `t${value}`);
  assert.equal(say({}), 'Registrado em t5');
  assert.equal(say({ live: true }), 'Lido na hora da pergunta');
  assert.equal(say({ copiedAtUtcMs: 9, live: true }), 'Cópia recebida em t9');
  const device = { kind: 'device', registered: 'a', fingerprint: null } as const;
  assert.equal(say({ target: device, atUtcMs: null }), 'Sem comunicação registrada');
});

test('uma ação confirmada que falhou não aparece como feita', () => {
  const card = { title: '', target: '', effect: '', details: [] };
  assert.equal(decisionText({ card, decision: 'approved', failed: true, message: 'Recusado lá.' }), 'Recusado lá.');
  assert.match(decisionText({ card, decision: 'declined', failed: false, message: null }), /Nada foi feito/);
  assert.match(doneText({ tool: 'search_games', error: true, decided: null }), /sem resultado/);
  assert.equal(countdown(61_000), '1:01');
  assert.equal(countdown(-5), '0:00');
});

test('as mensagens viram perguntas com consultas, textos e o fim', () => {
  const usage = { input: 0, output: 0 };
  const result = { callId: 'c', tool: 'search_memory', content: '{}', error: false, categories: [], sources: [source({})], decided: null };
  const messages: Message[] = [
    { id: 1, atUtcMs: 1, body: { role: 'user', text: 'Oi' } },
    { id: 2, atUtcMs: 2, body: { role: 'assistant', text: '', calls: [{ id: 'c', name: 'search_memory' }], problem: null, usage } },
    { id: 3, atUtcMs: 3, body: { role: 'tools', results: [result] } },
  ];
  assert.equal(groupTurns(messages)[0].open, true);
  messages.push({ id: 4, atUtcMs: 4, body: { role: 'assistant', text: 'Pronto', calls: [], problem: 'network', usage } });
  const [turn] = groupTurns(messages);
  assert.deepEqual([turn.open, turn.problem, turn.parts.map(part => part.type)], [false, 'network', ['tool', 'text']]);
  assert.equal(sourcesByName(messages).get('f1')?.title, 'a.txt');
});
