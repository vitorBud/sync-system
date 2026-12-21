import assert from 'node:assert/strict';
import test from 'node:test';
import { BASE_RADIUS, beatPhase, breath, fieldState, SYNC_BEAT } from './fieldMotion.ts';

test('a batida se repete no mesmo intervalo e a fase fica entre 0 e 1', () => {
  for (let time = 0; time < SYNC_BEAT * 10; time += 0.37) {
    const phase = beatPhase(time);
    assert.ok(phase >= 0 && phase < 1);
    assert.ok(Math.abs(beatPhase(time + SYNC_BEAT) - phase) < 1e-9);
  }
});

test('a esfera contrai antes da batida e expande logo depois', () => {
  assert.ok(breath(0.995) < 1);
  assert.ok(breath(0.01) > 1.02);
  assert.ok(Math.abs(breath(0.6) - 1) < 0.002);
});

test('há uma esfera só, perto do centro e dentro do canvas', () => {
  for (let time = 0; time < SYNC_BEAT * 10; time += 0.11) {
    const state = fieldState(time);
    assert.equal(state.count, 1);
    assert.equal(state.bodies.length, 1);
    const [body] = state.bodies;
    assert.ok(Math.hypot(body.x, body.y) < 0.02);
    assert.ok(body.r > BASE_RADIUS * 0.95 && body.r < BASE_RADIUS * 1.05);
    assert.ok(Math.abs(body.y) + body.r * 1.7 < 0.5);
  }
});
