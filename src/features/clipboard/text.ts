// Textos da área de transferência, sem React, para teste direto no Node.
import type { Activity, Delivery, Kind, Outcome, Refusal, Shortcut } from './api';

export const kindLabels: Record<Kind, string> = { text: 'Texto', link: 'Link', image: 'Imagem' };

const refusals: Record<Refusal, string> = {
  empty: 'não havia conteúdo',
  hidden: 'o aplicativo de origem marcou como oculto',
  received: 'veio de outro computador',
  blockedApplication: 'o aplicativo está bloqueado',
  secret: 'parece ser uma senha, chave ou token',
  tooLarge: 'passa do limite de 256 KB de texto ou 8 MB de imagem',
  unsupported: 'só texto, links e imagens podem ser enviados',
  needsPermission: 'o macOS não deixou o SYNC ler',
  busy: 'outro aplicativo estava usando a área de transferência',
};

/** O que aconteceu e, quando depende da pessoa, o próximo passo. */
const outcomes: Record<Exclude<Outcome, 'kept' | 'repeating' | 'received'>, string> = {
  applied: 'recebeu',
  duplicate: 'já tinha este conteúdo',
  notAllowed: 'não aceitou. Lá, ligue Receber para este computador',
  paused: 'está com o compartilhamento desligado ou pausado',
  tooLarge: 'recusou pelo tamanho',
  expired: 'recebeu tarde demais e descartou',
  busy: 'estava ocupado. Tente de novo',
  refused: 'não aceita este tipo de conteúdo',
  unreachable: 'não respondeu. Confirme se o SYNC está aberto lá',
  updateRequired: 'precisa de uma versão mais nova do SYNC',
  unconfirmed: 'não confirmou. Confira lá antes de enviar de novo',
  cancelled: 'não recebeu, porque o envio foi cancelado',
};

const arrived = (outcome: Outcome) => outcome === 'applied' || outcome === 'duplicate';

export function activityText({ kind, outcome, refusal }: Pick<Activity, 'kind' | 'outcome' | 'refusal'>, name: string) {
  if (outcome === 'kept') return `Não saiu daqui: ${refusal ? refusals[refusal] : 'motivo desconhecido'}`;
  if (outcome === 'repeating') return 'Pausado por 5 minutos: cópias demais seguidas, como dois programas se respondendo';
  const what = kind ? kindLabels[kind] : 'Conteúdo';
  return outcome === 'received' ? `${what} de ${name}` : `${what} para ${name}: ${outcomes[outcome]}`;
}

export function activityTone(outcome: Outcome) {
  return arrived(outcome) || outcome === 'received' ? 'good' : outcome === 'kept' || outcome === 'cancelled' ? undefined : 'bad';
}

/** Resultado de um envio pedido na tela. */
export function sendText(deliveries: readonly Delivery[], nameOf: (fingerprint: string) => string) {
  const failed = deliveries.filter(item => !arrived(item.outcome));
  const reasons = failed.map(item => `${nameOf(item.fingerprint)} ${outcomes[item.outcome as keyof typeof outcomes] ?? 'não confirmou'}.`).join(' ');
  if (!failed.length) {
    return { text: deliveries.length === 1 ? `${nameOf(deliveries[0].fingerprint)} ${outcomes[deliveries[0].outcome as 'applied']}.`
      : `Os ${deliveries.length} computadores têm o conteúdo.`, error: false };
  }
  return { text: failed.length < deliveries.length ? `Nem todos receberam. ${reasons}` : reasons, error: true };
}

export function shortcutText(shortcut: Shortcut, mac: boolean) {
  return (mac ? '⌃ ⌥ ⌘ ' : 'Ctrl + Shift + Alt + ') + shortcut.toUpperCase();
}

/** Uma pausa de mais de um dia só existe quando a pessoa pediu para esperar por ela. */
export function pauseText(until: number, now: number, format: (at: number) => string) {
  return until - now > 25 * 3_600_000 ? 'Pausada até você retomar.' : `Pausada até ${format(until)}.`;
}

export function sizeText(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  const [value, unit] = bytes < 1024 * 1024 ? [bytes / 1024, 'KB'] : [bytes / 1024 / 1024, 'MB'];
  return `${value.toLocaleString('pt-BR', { maximumFractionDigits: 1 })} ${unit}`;
}
