import assert from 'node:assert/strict';
import test from 'node:test';
import { citedSources, parseInline, parseMarkdown } from './markdown.ts';

test('blocos comuns de uma resposta', () => {
  const blocks = parseMarkdown('# Título\n\nUm **forte** e `código`.\n\n- um\n- dois\n\n1. a\n2. b\n\n> citação\n\n---\n\n```rust\nfn x() {}\n# não é título\n```');
  assert.deepEqual(blocks.map(block => block.type), ['heading', 'paragraph', 'list', 'list', 'quote', 'rule', 'code']);
  assert.deepEqual(blocks[6], { type: 'code', language: 'rust', text: 'fn x() {}\n# não é título' });
  assert.deepEqual(parseMarkdown('| a | b |\n| - | - |\n| 1 | 2 |')[0], {
    type: 'table',
    head: [[{ type: 'text', text: 'a' }], [{ type: 'text', text: 'b' }]],
    rows: [[[{ type: 'text', text: '1' }], [{ type: 'text', text: '2' }]]],
  });
});

test('um bloco de código que ainda está chegando já aparece como código', () => {
  assert.deepEqual(parseMarkdown('```\nmeio'), [{ type: 'code', language: '', text: 'meio' }]);
});

test('HTML e imagens continuam sendo texto, e um link mostra para onde vai', () => {
  const html = '<img src=x onerror=alert(1)><script>x</script>';
  assert.deepEqual(parseInline(html), [{ type: 'text', text: html }]);
  assert.deepEqual(parseInline('![foto](https://example.com/a.png?dados=1)'),
    [{ type: 'text', text: 'foto (https://example.com/a.png?dados=1)' }]);
  assert.deepEqual(parseInline('[banco](javascript:alert`1`)')[0], { type: 'text', text: 'banco (javascript:alert`1`)' });
});

test('nomes com sublinhado e asteriscos soltos não viram ênfase', () => {
  assert.deepEqual(parseInline('meu_arquivo_final.txt e 2 * 3 * 4'), [{ type: 'text', text: 'meu_arquivo_final.txt e 2 * 3 * 4' }]);
  assert.deepEqual(parseInline('_isto_ sim'), [{ type: 'em', text: 'isto' }, { type: 'text', text: ' sim' }]);
});

test('fontes citadas, sem contar o que está em código', () => {
  assert.deepEqual(citedSources(['Em Downloads [f1], no MacBook [d2, f1].\n\n- outro [p3]\n\n`[f9]` [x1] [nota]']), ['f1', 'd2', 'p3']);
});

test('textos longos e repetitivos são lidos em tempo curto', () => {
  const started = performance.now();
  for (const text of ['*'.repeat(20_000), '[a'.repeat(10_000), '`'.repeat(20_000), '_a'.repeat(10_000), '|-'.repeat(5_000) + '\n' + '|-'.repeat(5_000)]) parseMarkdown(text);
  assert.ok(performance.now() - started < 1500, `${performance.now() - started} ms`);
});
