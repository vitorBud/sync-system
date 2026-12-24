import assert from 'node:assert/strict';
import test from 'node:test';
import { canRecoverMemory } from './copies.ts';

test('só uma falha do banco oferece restauração, não uma indisponibilidade passageira', () => {
  for (const code of ['unsupportedSchema', 'invalidSchema', 'database']) assert.ok(canRecoverMemory({ code }));
  for (const error of [{ code: 'storageUnavailable' }, { code: 'backupFailed' }, 'database', null, undefined]) {
    assert.ok(!canRecoverMemory(error));
  }
});
