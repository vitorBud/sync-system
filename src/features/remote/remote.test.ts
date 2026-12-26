import assert from 'node:assert/strict';
import test from 'node:test';
import type { Gesture, Message } from './api.ts';
import { chordsFor, Keyboard } from './keyboard.ts';
import { codecOf, Outbox, placeOf, readPacket, wheelOf } from './stream.ts';
import { answerText, askedText, durationText, failuresText, guardText, passwordProblem, recordText, stopKeys, unattendedText, usedText } from './text.ts';

const event = (code: string, key: string, more = {}) => ({
  code, key, repeat: false, ctrlKey: false, altKey: false, metaKey: false, isComposing: false, ...more,
});

function keyboard(options = {}) {
  const sent: string[] = [];
  const keys = new Keyboard((gesture: Gesture) => {
    if (gesture.do === 'key') sent.push((gesture.down ? '+' : '-') + gesture.code);
    if (gesture.do === 'text') sent.push('"' + gesture.text);
  }, { physical: false, swap: false, mac: false, ...options });
  return { keys, sent };
}

test('letras viram texto e o Shift que as formou não aperta nada lá', () => {
  const { keys, sent } = keyboard();
  assert.equal(keys.down(event('ShiftLeft', 'Shift')), true);
  assert.equal(keys.down(event('Digit2', '@')), false);
  keys.text('@');
  keys.up(event('Digit2', '@'));
  keys.up(event('ShiftLeft', 'Shift'));
  assert.equal(keys.down(event('Quote', 'Dead')), false);
  assert.equal(keys.down(event('KeyA', 'a', { isComposing: true })), false);
  keys.text('á\n');
  assert.deepEqual(sent, ['"@', '"á']);
});

test('atalhos seguem pela posição e trocam Ctrl por ⌘ entre sistemas', () => {
  const windows = keyboard({ swap: true });
  windows.keys.down(event('ControlLeft', 'Control', { ctrlKey: true }));
  assert.equal(windows.keys.down(event('KeyC', 'c', { ctrlKey: true })), true);
  windows.keys.up(event('KeyC', 'c'));
  windows.keys.up(event('ControlLeft', 'Control'));
  assert.deepEqual(windows.sent, ['+MetaLeft', '+KeyC', '-KeyC', '-MetaLeft']);

  // Com ⌘ apertado, o macOS não avisa que a letra foi solta.
  const mac = keyboard({ swap: true, mac: true });
  mac.keys.down(event('MetaLeft', 'Meta', { metaKey: true }));
  mac.keys.down(event('KeyV', 'v', { metaKey: true }));
  mac.keys.up(event('MetaLeft', 'Meta'));
  assert.deepEqual(mac.sent, ['+ControlLeft', '+KeyV', '-KeyV', '-ControlLeft']);
});

test('AltGr e Option escrevem; Alt sozinho e com clique continuam valendo', () => {
  const windows = keyboard();
  windows.keys.down(event('ControlLeft', 'Control', { ctrlKey: true }));
  windows.keys.down(event('AltRight', 'AltGraph', { ctrlKey: true, altKey: true }));
  assert.equal(windows.keys.down(event('KeyQ', '/', { ctrlKey: true, altKey: true, altGraph: true })), false);
  windows.keys.up(event('AltRight', 'AltGraph'));
  windows.keys.up(event('ControlLeft', 'Control'));
  assert.deepEqual(windows.sent, []);

  const mac = keyboard({ mac: true });
  mac.keys.down(event('AltLeft', 'Alt', { altKey: true }));
  assert.equal(mac.keys.down(event('KeyC', 'ç', { altKey: true })), false);
  mac.keys.up(event('AltLeft', 'Alt'));
  mac.keys.down(event('AltLeft', 'Alt', { altKey: true }));
  mac.keys.up(event('AltLeft', 'Alt'));
  mac.keys.down(event('ShiftLeft', 'Shift'));
  mac.keys.arm();
  mac.keys.up(event('ShiftLeft', 'Shift'));
  assert.deepEqual(mac.sent, ['+AltLeft', '-AltLeft', '+ShiftLeft', '-ShiftLeft']);
});

test('perder o foco solta tudo, e teclas de energia ou mídia nunca seguem', () => {
  const { keys, sent } = keyboard({ physical: true });
  keys.down(event('ShiftLeft', 'Shift'));
  keys.down(event('KeyW', 'W'));
  keys.release();
  keys.up(event('KeyW', 'w'));
  assert.deepEqual(sent, ['+ShiftLeft', '+KeyW', '-KeyW', '-ShiftLeft']);
  sent.length = 0;
  for (const code of ['Power', 'AudioVolumeUp', 'BrowserBack', 'Fn', '']) keys.down(event(code, code));
  assert.deepEqual(sent, []);
  keys.chord(chordsFor('windows')[0].codes);
  assert.deepEqual(sent, ['+AltLeft', '+Tab', '-Tab', '-AltLeft']);
});

test('pacotes de vídeo, som e avisos são separados, e o formato sai do SPS', () => {
  const packet = (kind: number, key: number, at: bigint, data: Uint8Array) => {
    const bytes = new Uint8Array(10 + data.length);
    bytes.set([kind, key]);
    new DataView(bytes.buffer).setBigUint64(2, at, true);
    bytes.set(data, 10);
    return bytes.buffer;
  };
  const sps = new Uint8Array([0, 0, 0, 1, 0x67, 0x64, 0x0c, 0x28, 0xac]);
  const video = readPacket(packet(1, 1, 5_000_000_000n, sps));
  assert.ok(video?.kind === 'video' && video.key && video.atUs === 5_000_000_000);
  assert.equal(codecOf(video.data), 'avc1.640c28');
  assert.equal(codecOf(new Uint8Array([0, 0, 1, 0x65, 1, 2, 3, 4])), undefined);
  const notice = readPacket(packet(3, 0, 0n, new TextEncoder().encode('{"type":"latency","ms":12}')));
  assert.deepEqual(notice, { kind: 'notice', notice: { type: 'latency', ms: 12 } });
  assert.equal(readPacket(packet(3, 0, 0n, new TextEncoder().encode('{'))), undefined);
  assert.equal(readPacket(packet(9, 0, 0n, sps)), undefined);
  assert.equal(readPacket(new ArrayBuffer(4)), undefined);
});

test('o ponteiro acerta a imagem mesmo com faixas nas laterais', () => {
  const area = { left: 100, top: 50, width: 1000, height: 500 };
  const image = { width: 1000, height: 1000 };
  assert.deepEqual(placeOf(area, image, 350, 50), { x: 0, y: 0 });
  assert.deepEqual(placeOf(area, image, 600, 300), { x: 32768, y: 32768 });
  assert.equal(placeOf(area, image, 200, 300), null);
  assert.deepEqual(placeOf(area, image, 200, 300, true), { x: 0, y: 32768 });
  assert.equal(placeOf({ ...area, width: 0 }, image, 1, 1), null);
  assert.deepEqual(wheelOf({ deltaX: 0, deltaY: 3, deltaMode: 1 }), { x: 0, y: 99 });
  assert.deepEqual(wheelOf({ deltaX: 9e9, deltaY: -0.2, deltaMode: 0 }), { x: 3000, y: -0 });
});

test('gestos saem em ordem, um lote por vez, sem movimentos repetidos', async () => {
  const batches: [Message[], number][] = [];
  let free = () => {};
  const outbox = new Outbox((messages, seen) => { batches.push([messages, seen]); return new Promise<void>(done => { free = done; }); });
  const move = (x: number): Message => ({ type: 'gesture', gesture: { do: 'move', x, y: 0 } });
  outbox.push(move(1));
  outbox.push(move(2), move(3), { type: 'refresh' }, move(4));
  for (let count = 0; count < 12; count++) outbox.read();
  assert.equal(batches.length, 1);
  free();
  await new Promise(done => setTimeout(done));
  assert.deepEqual(batches[1], [[move(3), { type: 'refresh' }, move(4)], 12]);
});

test('os textos dizem o que aconteceu e o próximo passo', () => {
  assert.match(answerText({ result: 'notAllowed' }), /ligue Ver esta tela/);
  assert.equal(askedText({ control: false, audio: false }), 'ver a tela');
  assert.equal(askedText({ control: true, audio: true }), 'ver a tela, controlar o mouse e o teclado e ouvir o som');
  assert.equal(usedText({ control: true, audio: false }), 'Viu a tela e controlou');
  assert.equal(durationText(59_400), '59 s');
  assert.equal(durationText(3_900_000), '1 h 5 min');
  const record = { id: '', fingerprint: '', name: '', control: false, audio: false, unattended: true, startedAtUtcMs: 0 };
  assert.equal(recordText({ ...record, endedAtUtcMs: 120_000, ending: 'local' }), 'Viu a tela · com senha · 2 min · encerrada aqui');
  assert.equal(recordText({ ...record, endedAtUtcMs: null, ending: null }), 'Viu a tela · com senha · fim não registrado');
  assert.equal(unattendedText({ unattended: true, unattendedUntilUtcMs: 5 }, () => '15:30'), 'Ligado até 15:30.');
  assert.equal(stopKeys('X', true), '⌃ ⌥ ⌘ X');
});

test('a senha avisa o que falta, quantas tentativas restam e o que houve aqui', () => {
  assert.equal(passwordProblem('varanda-azul-42', 'varanda-azul-42'), '');
  assert.match(passwordProblem('varanda-azul-42', 'varanda'), /iguais/);
  assert.match(passwordProblem('curta', 'curta'), /10 caracteres/);
  for (const weak of ['1234567890', 'aaaaaaaaaaaa', 'MinhaSenha-27']) assert.match(passwordProblem(weak, weak), /adivinhar/);
  assert.match(answerText({ result: 'wrongPassword', left: 3 }), /mais 3 erros/);
  assert.match(answerText({ result: 'wrongPassword', left: 1 }), /Mais um erro/);
  assert.match(answerText({ result: 'passwordPaused', minutes: 15 }), /em 15 min/);
  const at = () => '15:30';
  assert.equal(failuresText({ passwordFailures: 0, passwordPausedUntilUtcMs: null }, at), '');
  assert.match(failuresText({ passwordFailures: 1, passwordPausedUntilUtcMs: null }, at), /1 senha errada/);
  assert.match(failuresText({ passwordFailures: 5, passwordPausedUntilUtcMs: 9 }, at), /até 15:30/);
});

test('a tela de login só aparece como ligada quando o serviço atende o par', () => {
  const guard = { installed: true, responding: true, outdated: false, peers: [{ fingerprint: 'a', current: true }] };
  assert.match(guardText(guard, 'a'), /^Ligado\. /);
  assert.match(guardText(guard, 'b'), /^Desligado/);
  assert.match(guardText({ ...guard, outdated: true }, 'a'), /versão anterior/);
  assert.match(guardText({ ...guard, peers: [{ fingerprint: 'a', current: false }] }, 'a'), /permite menos/);
  assert.match(guardText({ ...guard, responding: false, peers: [] }, 'a'), /não respondeu/);
});
