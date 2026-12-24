import type { ConnectStatus, FileRequest, Pairing, RouteOffer, Transfer } from './api.ts';

/** Prazo do backend para aceitar uma transferência recebida (`transfer::WAIT`). */
export const TRANSFER_WAIT_MS = 75_000;

export type PendingAction =
  | { kind: 'pairing'; id: string; pairing: Pairing; expiresAtUtcMs: number }
  | { kind: 'fileRequest'; id: string; request: FileRequest; expiresAtUtcMs: number | null }
  | { kind: 'route'; id: string; offer: RouteOffer; expiresAtUtcMs: number }
  | { kind: 'incoming'; id: string; transfer: Transfer; expiresAtUtcMs: number }
  | { kind: 'outgoing'; id: string; transfer: Transfer; expiresAtUtcMs: number };

/**
 * Tudo o que depende de uma resposta de quem está diante deste computador, em ordem de urgência.
 * `outgoing` não pede ação aqui: avisa que o outro computador precisa aceitar a tempo.
 */
export function pendingActions(status: ConnectStatus | undefined): PendingAction[] {
  if (!status) return [];
  const actions: PendingAction[] = [
    ...status.transfers.filter(transfer => transfer.incoming && transfer.state === 'awaitingDestination')
      .map(transfer => ({ kind: 'incoming' as const, id: transfer.id, transfer, expiresAtUtcMs: transfer.atUtcMs + TRANSFER_WAIT_MS })),
    ...status.fileRequests.map(request => ({ kind: 'fileRequest' as const, id: request.id, request,
      expiresAtUtcMs: request.expiresAtUtcMs ?? null })),
    ...(status.routeOffers ?? []).map(offer => ({ kind: 'route' as const, id: offer.id, offer, expiresAtUtcMs: offer.expiresAtUtcMs })),
    ...status.pairings.filter(pairing => !pairing.confirmed)
      .map(pairing => ({ kind: 'pairing' as const, id: pairing.id, pairing, expiresAtUtcMs: pairing.expiresAtUtcMs })),
    ...status.transfers.filter(transfer => !transfer.incoming && transfer.state === 'waitingForAcceptance')
      .map(transfer => ({ kind: 'outgoing' as const, id: transfer.id, transfer, expiresAtUtcMs: transfer.atUtcMs + TRANSFER_WAIT_MS })),
  ];
  return actions;
}

/** Quantidade que pede ação local. Envios aguardando o outro lado não contam. */
export function actionCount(actions: readonly PendingAction[]) {
  return actions.filter(action => action.kind !== 'outgoing').length;
}

/** Segundos restantes, sem passar de zero. `null` quando o prazo é desconhecido. */
export function secondsLeft(expiresAtUtcMs: number | null, now: number) {
  return expiresAtUtcMs === null ? null : Math.max(0, Math.ceil((expiresAtUtcMs - now) / 1000));
}

export function formatCountdown(seconds: number) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** Itens que surgiram desde a última leitura, para chamar a atenção só uma vez por item. */
export function newArrivals(actions: readonly PendingAction[], seen: ReadonlySet<string>) {
  return actions.filter(action => action.kind !== 'outgoing' && !seen.has(action.kind + ':' + action.id));
}
