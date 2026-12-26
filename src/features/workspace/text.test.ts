import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Offer, SharedLink, Space } from './api.ts';
import { continuations, decisions, directionOf, directions, eventText, gitFacts, linkText, planLines, relationText, reopenText, skips, steps } from './text.ts';

const git = { branch: 'main', commits: [], pending: 0, unsent: 0, behind: 0 };
const offer = (over: Partial<Offer> = {}, at = 10): Offer => ({ peer: 'a', peerName: 'PC', responding: true, receivedAtUtcMs: 20, joined: false, id: 'p', name: 'Projeto',
  sends: true, receives: true, context: { atUtcMs: at, git, recent: [], note: null, links: [] }, ...over });
const link = (over: Partial<SharedLink> = {}): SharedLink => ({ peer: 'a', name: 'PC', responding: true, supported: true, allowed: true, sends: true, receives: true,
  started: true, state: { kind: 'done', received: 0, left: 0 }, atUtcMs: 1, progress: null, ...over });
const space = (over: Partial<Space> = {}) => ({ branch: 'main', links: [link()], conflicts: 0, missing: 0, paused: false, ...over });
const plan = { receive: 0, receiveBytes: 0, replace: 0, delete: 0, conflicts: 0, same: 0, onlyHere: 0, refused: 0 };

test('continuar mostra cada projeto uma vez, do computador usado por último', () => {
  const list = continuations([offer({}, 5), offer({ peer: 'b' }, 9), offer({ id: 'q' }, 7)]);
  assert.deepEqual(list.map(item => [item.id, item.peer]), [['p', 'b'], ['q', 'a']]);
});

test('os passos dizem só o que falta', () => {
  assert.deepEqual(steps(offer({ joined: true }), space()), []);
  assert.equal(steps(offer()).length, 1);
  assert.match(steps(offer({ sends: false })).join(' '), /só dá para ver onde você parou/);
  const other = offer({ context: { ...offer().context, git: { ...git, branch: 'nova', unsent: 2 } } });
  const text = steps(other, space()).join(' ');
  assert.match(text, /mesma branch/);
  assert.match(text, /2 commits pelo Git/);
  assert.match(steps(offer(), space({ links: [link({ receives: false })] })).join(' '), /recebimento/);
  assert.match(steps(offer(), space({ links: [link({ state: { kind: 'preview', plan } })] })).join(' '), /prévia/);
});

test('o que não foi lido no Git não vira zero', () => {
  assert.deepEqual(gitFacts({ pending: null, unsent: null, behind: null }), ['Alterações não lidas']);
  assert.deepEqual(gitFacts({ pending: 1, unsent: 3, behind: 0 }), ['1 alteração sem commit', '3 commits não enviados']);
});

test('uma ligação só parece em dia quando a troca terminou', () => {
  const tone = (over: Partial<SharedLink>, there: Pick<Offer, 'receives'> | undefined = { receives: true }) => linkText(link(over), { paused: false }, there).tone;
  assert.equal(tone({}), 'ok');
  for (const over of [{ state: null }, { responding: false }, { allowed: false }, { supported: false }, { receives: false }, { state: { kind: 'interrupted' } as const },
    { state: { kind: 'done', received: 3, left: 1 } as const }, { state: { kind: 'denied' } as const }, { progress: { done: 1, total: 2, doneBytes: 1, bytes: 2 } }]) assert.notEqual(tone(over), 'ok', JSON.stringify(over));
  assert.equal(linkText(link(), { paused: true }, { receives: true }).tone, 'idle');
  assert.match(linkText(link({ state: null }), { paused: false }).text, /escolher a pasta lá/);
  assert.match(linkText(link({ receives: false }), { paused: false }, { receives: false }).text, /ainda não recebe/);
  // Uma decisão continua à vista mesmo com o outro computador desligado.
  assert.equal(tone({ responding: false, state: { kind: 'deletions', count: 3, total: 3, set: 'x' } }), 'attention');
});

test('a prévia separa o que chega do que troca e não mostra zeros', () => {
  const lines = planLines({ ...plan, receive: 5, replace: 2, receiveBytes: 2048, same: 1 });
  assert.deepEqual(lines, ['3 arquivos novos chegam', '2 arquivos daqui são trocados pelas versões de lá', '1 arquivo já é igual', '2 KiB para copiar']);
  assert.equal(planLines(plan).length, 1);
});

test('as decisões contam prévias, exclusões e conflitos', () => {
  assert.equal(decisions(space()), 0);
  assert.equal(decisions(space({ missing: 40, conflicts: 2, links: [link({ state: { kind: 'preview', plan } }), link({ receives: false, state: { kind: 'preview', plan } })] })), 4);
});

test('cada combinação de sentidos tem um nome, e a padrão não copia nada', () => {
  for (const sends of [true, false]) for (const receives of [true, false]) assert.deepEqual([directionOf({ sends, receives }).sends, directionOf({ sends, receives }).receives], [sends, receives]);
  assert.match(directions.find(item => item.id === 'none')!.help, /Nenhum arquivo/);
});

test('o Git compara sem inventar', () => {
  assert.equal(relationText({ sameBranch: false, relation: { kind: 'same' } }), 'Em outra branch.');
  assert.match(relationText({ sameBranch: true, relation: { kind: 'unknown' } }), /Não dá para comparar/);
  assert.match(relationText({ sameBranch: true, relation: { kind: 'diverged', here: 1, there: 2 } }), /1 commit só aqui e 2 só lá/);
});

test('reabrir diz que pediu, nunca que abriu', () => {
  assert.equal(reopenText({ asked: 2, failed: [] }).text, 'Pedi ao sistema para abrir 2 itens.');
  assert.equal(reopenText({ asked: 1, failed: ['Figma'] }).error, true);
  assert.equal(eventText('algo novo'), 'Atividade');
  assert.equal(new Set(skips.map(skip => skip.id)).size, 13);
});
