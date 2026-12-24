import type { Queued, Transfer } from './api.ts';

const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];

export function formatSize(bytes: number) {
  let unit = 0;
  let size = bytes;
  while (size >= 1024 && unit < units.length - 1) { size /= 1024; unit++; }
  return `${size.toLocaleString('pt-BR', { maximumFractionDigits: 1 })} ${units[unit]}`;
}

/** Quantidade, quando há mais de um item, e tamanho. */
export function transferSize(transfer: Pick<Transfer, 'items' | 'size'>) {
  return transfer.items > 1 ? `${transfer.items.toLocaleString('pt-BR')} itens · ${formatSize(transfer.size)}` : formatSize(transfer.size);
}

export function skippedText(skipped: number) {
  return skipped === 0 ? ''
    : skipped === 1 ? '1 item ficou de fora.' : `${skipped.toLocaleString('pt-BR')} itens ficaram de fora.`;
}

/** Entrar na fila não confirma nada: o outro computador ainda precisa aceitar. */
export function queuedText({ items, ignored }: Queued) {
  if (!items) return '';
  const count = items === 1 ? '1 item na fila.' : `${items.toLocaleString('pt-BR')} itens na fila.`;
  const reason = ignored ? ` ${skippedText(ignored)} Atalhos e nomes que o outro sistema não aceita não são enviados.` : '';
  return `${count} Aceite o recebimento no outro computador.${reason}`;
}

/** O que dizer sobre um envio que não está em andamento agora. */
export function waitingText(transfer: Pick<Transfer, 'state' | 'incoming'>) {
  if (transfer.state === 'paused') return 'Continua de onde parou quando os dois computadores se comunicarem.';
  if (transfer.state === 'queued') return 'Começa quando for a vez dele e o outro computador responder.';
  return '';
}
