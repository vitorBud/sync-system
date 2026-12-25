import assert from 'node:assert/strict';
import test from 'node:test';
import { activityText, activityTone, pauseText, sendText, shortcutText, sizeText } from './text.ts';

const nameOf = (key: string) => ({ a: 'PC Gamer', b: 'Avell' })[key] ?? 'Dispositivo pareado';

test('um envio só é dado como recebido quando o destino confirma', () => {
  assert.deepEqual(sendText([{ fingerprint: 'a', outcome: 'applied' }], nameOf), { text: 'PC Gamer recebeu.', error: false });
  assert.equal(sendText([{ fingerprint: 'a', outcome: 'applied' }, { fingerprint: 'b', outcome: 'duplicate' }], nameOf).error, false);
  const partial = sendText([{ fingerprint: 'a', outcome: 'applied' }, { fingerprint: 'b', outcome: 'unconfirmed' }], nameOf);
  assert.equal(partial.error, true);
  assert.match(partial.text, /^Nem todos receberam\. Avell não confirmou/);
  assert.doesNotMatch(partial.text, /PC Gamer/);
  assert.equal(sendText([{ fingerprint: 'b', outcome: 'unreachable' }], nameOf).error, true);
});

test('a atividade diz o motivo sem mostrar o conteúdo', () => {
  assert.equal(activityText({ kind: null, outcome: 'kept', refusal: 'secret' }, ''), 'Não saiu daqui: parece ser uma senha, chave ou token');
  assert.equal(activityText({ kind: 'image', outcome: 'received', refusal: null }, 'Avell'), 'Imagem de Avell');
  assert.match(activityText({ kind: 'text', outcome: 'notAllowed', refusal: null }, 'Avell'), /^Texto para Avell: não aceitou\. Lá, ligue Receber/);
  assert.equal(activityTone('received'), 'good');
  assert.equal(activityTone('kept'), undefined);
  assert.equal(activityTone('unreachable'), 'bad');
});

test('pausa, atalho e tamanho usam palavras simples', () => {
  const format = () => '15:30';
  assert.equal(pauseText(3_600_000, 0, format), 'Pausada até 15:30.');
  assert.equal(pauseText(253_402_300_799_000, Date.now(), format), 'Pausada até você retomar.');
  assert.equal(shortcutText('c', true), '⌃ ⌥ ⌘ C');
  assert.equal(shortcutText('s', false), 'Ctrl + Shift + Alt + S');
  assert.equal(sizeText(900), '900 B');
  assert.equal(sizeText(1536), '1,5 KB');
  assert.equal(sizeText(8 * 1024 * 1024), '8 MB');
});
