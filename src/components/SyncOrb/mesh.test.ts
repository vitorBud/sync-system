import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createMesh, placeMesh, REACH } from './mesh.ts';

test('a malha é uma esfera geodésica fechada', () => {
  for (const frequency of [1, 5, 7]) {
    const mesh = createMesh(frequency);
    assert.equal(mesh.points.length / 3, 10 * frequency ** 2 + 2);
    assert.equal(mesh.edges.length / 2, 30 * frequency ** 2);
    for (let index = 0; index < mesh.points.length; index += 3) {
      assert.ok(Math.abs(Math.hypot(...mesh.points.slice(index, index + 3)) - 1) < 1e-6);
    }
  }
});

test('nenhum ponto sai da área do canvas, em qualquer instante', () => {
  const mesh = createMesh(7);
  const out = new Float32Array(mesh.points.length / 3 * 4);
  for (let seconds = 0; seconds < 400; seconds += 3.7) {
    placeMesh(mesh, seconds, out);
    for (let index = 0; index < out.length; index += 4) assert.ok(Math.hypot(out[index], out[index + 1]) <= REACH);
  }
});

test('o mesmo instante mostra o mesmo quadro, e só o alto se solta', () => {
  const mesh = createMesh(5);
  const first = placeMesh(mesh, 2, new Float32Array(mesh.points.length / 3 * 4));
  assert.deepEqual(placeMesh(mesh, 2, new Float32Array(first.length)), first);
  for (let index = 0; index < first.length; index += 4) if (first[index + 1] > 0) assert.equal(first[index + 3], 0);
});
