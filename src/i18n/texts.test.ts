import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { catalog, collect, collectNative, compared, compile, nativeCatalog, rustLiterals } from '../../scripts/texts.mjs';
import { and, listed, rustAnswer, rustText, use } from './language.ts';
import { __t } from './runtime.ts';

afterEach(() => use('pt'));

const marks = (text: string) => (text.match(/\{\w*\}/g) ?? []).sort();

test('every interface text has an English version, and none is left over', () => {
  const [known, all] = [catalog(), collect()];
  assert.deepEqual([...all].filter(([text]) => !Object.hasOwn(known, text)), []);
  assert.deepEqual(Object.keys(known).filter(text => !all.has(text)), []);
});

test('every message from Rust has an English version, and none is left over', () => {
  const [known, { needed, present }] = [nativeCatalog(), collectNative()];
  assert.deepEqual([...needed].filter(([text]) => !Object.hasOwn(known, text)), []);
  assert.deepEqual(Object.keys(known).filter(text => !present.has(text)), []);
});

test('translations keep every value and are never empty', () => {
  for (const [text, translated] of [...Object.entries(catalog()), ...Object.entries(nativeCatalog())]) {
    assert.ok(translated.trim(), text);
    assert.deepEqual(marks(translated), marks(text), text);
  }
});

test('a translated text is never compared as if it were a code', () => assert.deepEqual(compared(), []));

test('the build swaps visible texts and leaves codes alone', () => {
  const known = { 'Olá, {0}': 'Hello, {0}', Fechar: 'Close', 'Mais {0} itens': '{0} more items' };
  const out = compile("const a = `Olá, ${name}`;\nconst b = <button className=\"Fechar\" aria-label=\"Fechar\">Mais <b>{n}</b> itens</button>;\nif (x === 'Fechar') go();", 'a.tsx', known);
  assert.match(out, /__t\("Olá, \{0\}", \(name\)\)/);
  assert.match(out, /className="Fechar" aria-label=\{__t\("Fechar"\)\}/);
  assert.match(out, /__x\("Mais \{0\} itens", <b>\{n\}<\/b>\)/);
  assert.match(out, /x === 'Fechar'/);
  assert.equal(compile('const a = 1;', 'a.ts', known), 'const a = 1;');
});

test('texts written only to the terminal or used in tests are not collected', () => {
  const code = `fn a() { eprintln!("Falha: {error}"); Err("Tente de novo.") }\n// "Comentário."\n#[cfg(test)]\nmod tests { const A: &str = "Só no teste."; }`;
  assert.deepEqual(rustLiterals(code).map(({ text }) => text), ['Tente de novo.']);
});

test('without a choice the interface stays in Portuguese', () => {
  assert.equal(__t('Fechar'), 'Fechar');
  assert.equal(__t('{0} de {1}', 1, '{0}'), '1 de {0}');
  assert.equal(listed(['a', 'b', 'c']), 'a, b e c');
  assert.equal(and(), ' e ');
  assert.equal(rustAnswer('Tente de novo.'), 'Tente de novo.');
});

test('in English, messages from Rust change and names given by the person do not', () => {
  use('en', { Fechar: 'Close' }, {
    'Tente de novo.': 'Try again.', Documento: 'Document', 'Abrir jogo': 'Open game',
    'Confirme “{}” antes de continuar.': 'Confirm “{}” before continuing.', 'Use até {A} grupos com {B} condições.': '{A} groups, {B} conditions.',
  });
  assert.equal(__t('Fechar'), 'Close');
  assert.equal(rustText('Confirme “Abrir jogo” antes de continuar.'), 'Confirm “Open game” before continuing.');
  assert.equal(rustText('Use até 5 grupos com 8 condições.'), '5 groups, 8 conditions.');
  assert.deepEqual(rustAnswer({ name: 'Documento', reason: 'Tente de novo.', items: [{ title: 'Abrir jogo', count: 2, at: null }] }),
    { name: 'Documento', reason: 'Try again.', items: [{ title: 'Open game', count: 2, at: null }] });
  assert.equal(listed(['a', 'b']), 'a and b');
});
