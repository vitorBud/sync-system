import assert from 'node:assert/strict';
import test from 'node:test';
import { createFrameLoop } from './frameLoop.ts';
import { effectiveMotion, parseMotionPreference } from './preferences.ts';
import { latestVisibility, windowCanPaint } from './visibility.ts';

test('modo automático preserva o padrão antigo e escolhas explícitas permanecem válidas', () => {
  for (const input of [null, 'system', 'obsolete']) assert.equal(parseMotionPreference(input), 'automatic');
  for (const input of ['automatic', 'full', 'economy', 'reduced', 'off']) {
    assert.equal(parseMotionPreference(input), input);
  }
});

test('uma preferência de acessibilidade sobrepõe o movimento completo ou econômico', () => {
  for (const preference of ['automatic', 'full', 'economy', 'reduced'] as const) {
    assert.equal(effectiveMotion(preference, true), 'reduced');
    assert.equal(effectiveMotion(preference, false), preference);
  }
  assert.equal(effectiveMotion('off', true), 'off');
});

function frames() {
  const callbacks = new Map<number, FrameRequestCallback>();
  let sequence = 0;
  return {
    request(callback: FrameRequestCallback) {
      callbacks.set(++sequence, callback);
      return sequence;
    },
    cancel(id: number) { callbacks.delete(id); },
    get pending() { return callbacks.size; },
    step(time: number) {
      const scheduled = [...callbacks.values()];
      callbacks.clear();
      for (const callback of scheduled) callback(time);
    },
  };
}

test('o loop mantém um único pedido e cancela o quadro pendente ao parar', () => {
  const clock = frames();
  const paints: number[] = [];
  const loop = createFrameLoop(clock, () => 60, delta => paints.push(delta));
  loop.setRunning(true);
  loop.setRunning(true);
  assert.equal(clock.pending, 1);
  clock.step(100);
  clock.step(116.67);
  assert.equal(paints.length, 1);
  loop.setRunning(false);
  assert.equal(clock.pending, 0);
  clock.step(200);
  assert.equal(paints.length, 1);
});

test('o loop retoma sem contar o período pausado e limita deltas longos', () => {
  const clock = frames();
  const paints: number[] = [];
  const loop = createFrameLoop(clock, () => 60, delta => paints.push(delta));
  loop.setRunning(true);
  clock.step(100);
  clock.step(117);
  loop.setRunning(false);
  loop.setRunning(true);
  clock.step(2_000);
  clock.step(2_017);
  clock.step(8_000);
  assert.deepEqual(paints, [17, 17, 80]);
});

test('30, 60 e 120 Hz alteram a cadência sem acelerar o tempo da cena', () => {
  for (const displayHz of [30, 60, 120]) {
    const clock = frames();
    let elapsed = 0;
    const loop = createFrameLoop(clock, () => 45, delta => { elapsed += delta; });
    loop.setRunning(true);
    for (let frame = 0; frame <= displayHz; frame++) clock.step(frame * 1000 / displayHz);
    assert.ok(elapsed > 950 && elapsed <= 1000, 'tempo acumulado para ' + displayHz);
  }
});

test('a visibilidade usa o documento se a consulta nativa falhar', () => {
  assert.ok(windowCanPaint(false, null));
  assert.ok(windowCanPaint(false, true));
  assert.ok(!windowCanPaint(false, false));
  assert.ok(!windowCanPaint(true, null));
});

test('consultas antigas e resultados após desmontar não alteram a visibilidade', async () => {
  type Pending = { resolve: (value: boolean) => void; reject: () => void };
  const queries: Pending[] = [];
  const received: (boolean | null)[] = [];
  const controller = latestVisibility(() => new Promise((resolve, reject) => {
    queries.push({ resolve, reject });
  }), visible => received.push(visible));

  // Drain native promises and the delivery microtask without a frame or wall clock.
  const flush = () => new Promise<void>(resolve => setImmediate(resolve));
  controller.refresh();
  controller.refresh();
  await flush();
  queries[1].reject();
  queries[0].resolve(false);
  await flush();
  assert.deepEqual(received, [null]);

  controller.refresh();
  await flush();
  queries[2].resolve(true);
  await flush();
  assert.deepEqual(received, [null, true]);

  controller.refresh();
  await flush();
  controller.dispose();
  queries[3].resolve(false);
  await flush();
  assert.deepEqual(received, [null, true]);
});
