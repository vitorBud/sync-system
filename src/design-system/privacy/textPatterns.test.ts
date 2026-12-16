import assert from 'node:assert/strict';
import { test } from 'node:test';
import { maskedText, privateTextParts } from './textPatterns.ts';

test('campos técnicos em texto livre são detectados individualmente', () => {
  const input = '192.0.2.17:45120 · fe80::1%en0 · ::ffff:192.0.2.17 · [2001:db8::1]:3500 · 06:7e:1f:78:ab:91';
  assert.deepEqual(privateTextParts(input).flatMap(part => part.kind ? [part.kind] : []),
    ['endpoint', 'ipv6', 'ipv6', 'endpoint', 'mac']);
  assert.equal(maskedText(input), '•••••••• · •••••••• · •••••••• · •••••••• · ••••••••');
  assert.equal(maskedText('Origem 26b8b38e-f144-4b71-a8b5-dfb254926b95'), 'Origem ••••••••');
  assert.equal(maskedText('C:\\Users\\Perfil local\\arquivo.txt'), '••••••••');
});

test('chaves privadas e credenciais encontradas em texto não são oferecidas para revelação', () => {
  const input = '-----BEGIN PRIVATE KEY-----\nconteúdo\n-----END PRIVATE KEY----- · token=secreto';
  assert.deepEqual(privateTextParts(input).filter(part => part.kind), [
    { kind: 'blocked', text: '' },
    { kind: 'blocked', text: '' },
  ]);
  assert.equal(maskedText('https://usuário:senha@servidor.local/'), '••••••••');
});

test('métricas comuns e versões continuam legíveis', () => {
  const input = 'v0.1.9 · Windows 11 · 16 GiB · 42 °C · 1,6 MiB/s · 12:03:41';
  assert.equal(maskedText(input), input);
});
