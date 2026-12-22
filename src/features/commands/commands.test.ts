import assert from 'node:assert/strict';
import test from 'node:test';
import { isPaletteShortcut, normalize, rankCommands, type Command } from './commands.ts';

const noop = () => {};
const commands: Command[] = [
  { id: 'overview', label: 'Visão Geral', group: 'Ir para', run: noop },
  { id: 'devices', label: 'Dispositivos', group: 'Ir para', keywords: ['computadores', 'connect'], run: noop },
  { id: 'settings', label: 'Configurações', group: 'Ir para', keywords: ['preferências', 'movimento'], run: noop },
  { id: 'pc:1', label: 'MacBook', group: 'Computadores', run: noop },
  { id: 'hide', label: 'Ocultar dados sensíveis', group: 'Ações', keywords: ['privacidade'], run: noop },
];

const ids = (query: string) => rankCommands(commands, query).map(command => command.id);

test('a busca ignora acentos e maiúsculas', () => {
  assert.equal(normalize('  Visão   GERAL '), 'visao geral');
  assert.deepEqual(ids('visao'), ['overview']);
  assert.deepEqual(ids('CONFIGURAÇÕES'), ['settings']);
});

test('sem busca, todos os comandos aparecem na ordem original', () => {
  assert.deepEqual(ids(''), commands.map(command => command.id));
});

test('começo do nome vem antes de palavra-chave e de letras espalhadas', () => {
  assert.deepEqual(ids('mac'), ['pc:1']);
  assert.equal(ids('conf')[0], 'settings');
  assert.equal(ids('connect')[0], 'devices');
  assert.ok(ids('cfg').includes('settings'));
  assert.deepEqual(ids('priv'), ['hide']);
});

test('busca com várias palavras encontra começos de palavras', () => {
  assert.equal(ids('ocul sens')[0], 'hide');
});

test('nada encontrado devolve lista vazia', () => {
  assert.deepEqual(ids('xyzw'), []);
  // Letras espalhadas numa busca longa não contam: "elden" não encontra "Ocultar dados sensíveis".
  assert.deepEqual(ids('elden'), []);
});

test('o atalho é Ctrl+K no Windows e ⌘K no macOS', () => {
  const key = { key: 'k', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false };
  assert.equal(isPaletteShortcut({ ...key, ctrlKey: true }, false), true);
  assert.equal(isPaletteShortcut({ ...key, metaKey: true }, true), true);
  assert.equal(isPaletteShortcut({ ...key, metaKey: true }, false), false);
  assert.equal(isPaletteShortcut({ ...key, ctrlKey: true, shiftKey: true }, false), false);
  assert.equal(isPaletteShortcut({ ...key, key: 'K', ctrlKey: true }, false), true);
});
