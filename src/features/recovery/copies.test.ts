import assert from 'node:assert/strict';
import test from 'node:test';
import { canRecoverMemory, restartedText } from './copies.ts';

test('só uma falha do banco oferece restauração, não uma indisponibilidade passageira', () => {
  for (const code of ['unsupportedSchema', 'invalidSchema', 'database']) assert.ok(canRecoverMemory({ code }));
  for (const error of [{ code: 'storageUnavailable' }, { code: 'backupFailed' }, 'database', null, undefined]) {
    assert.ok(!canRecoverMemory(error));
  }
});

test('o aviso de banco danificado diz o que recomeçou e só promete guardar o que fica guardado', () => {
  assert.equal(restartedText([]), '');
  assert.match(restartedText(['games', 'storage']), /as listas recebidas e as pastas e análises do Armazenamento\. O arquivo danificado fica guardado/);
  assert.doesNotMatch(restartedText(['clipboard']), /guardado/);
  assert.match(restartedText(['outro']), /um banco local/);
});
