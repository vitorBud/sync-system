import assert from 'node:assert/strict';
import test from 'node:test';
import { formatSize, queuedText, skippedText, transferSize } from './transferText.ts';

test('tamanhos grandes usam a unidade certa', () => {
  assert.equal(formatSize(0), '0 B');
  assert.equal(formatSize(1536), '1,5 KiB');
  assert.equal(formatSize(3 * 1024 ** 3), '3 GiB');
  assert.equal(transferSize({ items: 1, size: 1024 }), '1 KiB');
  assert.equal(transferSize({ items: 1200, size: 1024 ** 2 }), '1.200 itens · 1 MiB');
});

test('entrar na fila nunca é descrito como enviado ou recebido', () => {
  assert.equal(queuedText({ items: 0, ignored: 0 }), '');
  const text = queuedText({ items: 3, ignored: 1 });
  assert.match(text, /^3 itens na fila\. Aceite o recebimento no outro computador\./);
  assert.match(text, /1 item ficou de fora/);
  assert.doesNotMatch(queuedText({ items: 3, ignored: 0 }), /enviad|recebid|conclu/i);
  assert.equal(skippedText(0), '');
});
