import assert from 'node:assert/strict';
import test from 'node:test';
import type { ConnectStatus, Transfer } from './api.ts';
import { actionCount, formatCountdown, newArrivals, pendingActions, secondsLeft, TRANSFER_WAIT_MS } from './pending.ts';

const transfer = (id: string, incoming: boolean, state: Transfer['state']): Transfer =>
  ({ id, peerName: 'Outro', name: 'teste.txt', incoming, bytes: 0, size: 10, state, bytesPerSecond: 0, atUtcMs: 1_000, saved: false,
    items: 1, itemsDone: 0, skipped: 0, resumable: false, canRetry: false });
const status = (change: Partial<ConnectStatus>) => ({ pairings: [], fileRequests: [], transfers: [], ...change }) as ConnectStatus;

test('a central lista primeiro o que vence ao chegar e só conta o que pede ação aqui', () => {
  const actions = pendingActions(status({
    transfers: [transfer('saindo', false, 'waitingForAcceptance'), transfer('chegando', true, 'awaitingDestination'),
      transfer('copiando', true, 'streaming')],
    fileRequests: [{ id: 'pedido', title: 'teste.txt', peerName: 'Outro', expiresAtUtcMs: 9_000 }],
    routeOffers: [{ id: 'rota', peerName: 'Outro', expiresAtUtcMs: 7_000 }],
    pairings: [{ id: 'par', name: 'Outro', incoming: true, expiresAtUtcMs: 5_000, confirmed: false },
      { id: 'confirmado', name: 'Outro', incoming: true, expiresAtUtcMs: 5_000, confirmed: true }],
  }));
  assert.deepEqual(actions.map(action => action.kind + ':' + action.id),
    ['incoming:chegando', 'fileRequest:pedido', 'route:rota', 'pairing:par', 'outgoing:saindo']);
  assert.equal(actionCount(actions), 4);
  assert.equal(actions[0].expiresAtUtcMs, 1_000 + TRANSFER_WAIT_MS);
  assert.deepEqual(pendingActions(undefined), []);
});

test('pedidos de versões anteriores, sem prazo informado, não mostram contagem', () => {
  const [request] = pendingActions(status({ fileRequests: [{ id: 'antigo', title: 'a', peerName: 'b' }] }));
  assert.equal(request.expiresAtUtcMs, null);
  assert.equal(secondsLeft(null, 0), null);
});

test('a contagem arredonda para cima, para em zero e usa minutos e segundos', () => {
  assert.equal(secondsLeft(10_500, 10_000), 1);
  assert.equal(secondsLeft(10_000, 20_000), 0);
  assert.equal(formatCountdown(75), '1:15');
  assert.equal(formatCountdown(5), '0:05');
});

test('a atenção da janela é pedida uma vez por item novo e nunca para envios próprios', () => {
  const actions = pendingActions(status({ transfers: [transfer('chegando', true, 'awaitingDestination'),
    transfer('saindo', false, 'waitingForAcceptance')] }));
  assert.deepEqual(newArrivals(actions, new Set()).map(action => action.id), ['chegando']);
  assert.deepEqual(newArrivals(actions, new Set(['incoming:chegando'])), []);
});
