import assert from 'node:assert/strict';
import test from 'node:test';
import { isNewInstallation, steps } from './setup.ts';

test('a configuração inicial só aparece numa instalação sem nada configurado', () => {
  const fresh = { seen: false, identified: false, computers: 0, connectEnabled: false, connectName: '', peers: 0, memoryEnabled: false };
  assert.equal(isNewInstallation(fresh), true);
  const used = [{ seen: true }, { identified: true }, { computers: 1 }, { connectEnabled: true }, { connectName: 'Mac' }, { peers: 1 }, { memoryEnabled: true }];
  for (const change of used) assert.equal(isNewInstallation({ ...fresh, ...change }), false, JSON.stringify(change));
});

test('os passos seguem a ordem em que um depende do outro', () => {
  const order = steps.map(step => step.id);
  assert.ok(order.indexOf('connect') < order.indexOf('pairing'));
  assert.equal(new Set(order).size, 5);
});
