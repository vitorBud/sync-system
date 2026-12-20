import assert from 'node:assert/strict';
import test from 'node:test';
import { grantGap, withoutReceivedFiles, type Peer, type ShareGrant } from './api.ts';

const scope = { id: '483ec96e-7540-4ee9-8a44-20dca3be357e', authorizedAtUtcMs: 1 };
const grant = (change: Partial<ShareGrant>): ShareGrant => ({ categories: [], folders: [], projects: [], ...change });

test('compartilhar arquivos ou projetos exige uma fonte escolhida', () => {
  assert.equal(grantGap(grant({})), null);
  assert.equal(grantGap(grant({ categories: ['files'] })), 'noFolder');
  assert.equal(grantGap(grant({ categories: ['files'], folders: [scope] })), null);
  assert.equal(grantGap(grant({ categories: ['git'] })), 'noProject');
  assert.equal(grantGap(grant({ categories: ['continuity'], projects: [scope] })), null);
  assert.equal(grantGap(grant({ categories: ['device', 'games'] })), null);
});

test('a busca só aponta origens que sincronizaram e não enviaram arquivos', () => {
  const peer = (fingerprint: string, lastSuccessAtUtcMs: number | null, receivedFiles: number) =>
    ({ fingerprint, sync: { lastSuccessAtUtcMs, receivedFiles } }) as Peer;
  const peers = [peer('a', 1, 0), peer('b', 1, 4), peer('c', null, 0), peer('d', 1, 0)];
  assert.deepEqual(withoutReceivedFiles(peers, null), [1, 4]);
  assert.deepEqual(withoutReceivedFiles(peers, 'd'), [4]);
  assert.deepEqual(withoutReceivedFiles(peers, 'b'), []);
});
