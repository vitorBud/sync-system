import assert from 'node:assert/strict';
import { test } from 'node:test';
import { publicUrls } from './update-urls.mjs';

const api = id => `https://api.github.com/repos/dono/projeto/releases/assets/${id}`;
const assets = [{ id: 11, name: 'App_1.2.0_x64-setup.exe' }, { id: 12, name: 'App_1.2.0_aarch64.app.tar.gz' }];
const manifest = {
  version: '1.2.0', notes: 'Notas',
  platforms: { 'windows-x86_64': { url: api(11), signature: 'a' }, 'darwin-aarch64': { url: api(12), signature: 'b' } },
};

test('a atualização é baixada do endereço público, sem o limite de pedidos da API', () => {
  const fixed = publicUrls(manifest, assets, 'dono/projeto', 'v1.2.0');
  assert.deepEqual(fixed, {
    version: '1.2.0', notes: 'Notas',
    platforms: {
      'windows-x86_64': { url: 'https://github.com/dono/projeto/releases/download/v1.2.0/App_1.2.0_x64-setup.exe', signature: 'a' },
      'darwin-aarch64': { url: 'https://github.com/dono/projeto/releases/download/v1.2.0/App_1.2.0_aarch64.app.tar.gz', signature: 'b' },
    },
  });
  assert.deepEqual(publicUrls(fixed, assets, 'dono/projeto', 'v1.2.0'), fixed);
});

test('um arquivo de fora da versão impede a publicação', () => {
  for (const url of [api(99), 'https://exemplo.com/App.exe', 'https://github.com/dono/projeto/releases/download/v1.1.0/App.exe']) {
    assert.throws(() => publicUrls({ ...manifest, platforms: { 'windows-x86_64': { url, signature: 'a' } } }, assets, 'dono/projeto', 'v1.2.0'));
  }
});
