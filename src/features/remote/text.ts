// Textos do acesso remoto, sem React, para teste direto no Node.
import type { Answer, Ending, Permission, RemotePeer, SessionRecord } from './api';

type Refusal = Exclude<Answer['result'], 'started'>;

const answers: Record<Refusal, string> = {
  notAllowed: 'O outro computador ainda não permite. Nele, abra o SYNC em Dispositivos, escolha este computador e ligue Ver esta tela.',
  declined: 'O pedido foi recusado no outro computador.',
  expired: 'Ninguém respondeu no outro computador. Peça de novo quando houver alguém lá.',
  busy: 'O outro computador já está em uma sessão ou com outro pedido aberto. Tente de novo em instantes.',
  locked: 'A tela do outro computador está bloqueada. Alguém precisa desbloquear lá.',
  needsScreenPermission: 'O macOS do outro computador ainda não deixa o SYNC gravar a tela. Nele, abra o SYNC em Este computador e permita.',
  unsupported: 'O outro computador não consegue mostrar a tela com esta versão do sistema.',
  unsafe: 'O outro computador não conseguiu mostrar o aviso de sessão, então nada foi compartilhado. Reinicie o SYNC nele.',
};

export function answerText(result: Refusal) { return answers[result]; }

/** Por que a imagem parou, para quem estava vendo. */
const endings: Record<Ending, string> = {
  viewer: 'Você encerrou a sessão.',
  local: 'A sessão foi encerrada no outro computador.',
  revoked: 'O outro computador retirou a permissão, ou o prazo dela acabou.',
  dropped: 'A conexão caiu e não voltou a tempo. Confira a rede dos dois e peça de novo.',
  locked: 'A tela do outro computador foi bloqueada.',
  captureFailed: 'O outro computador parou de conseguir mostrar a tela. Peça de novo e, se repetir, reinicie o SYNC nele.',
  closed: 'O SYNC ou o Connect foi desligado no outro computador.',
  protocol: 'Os dois computadores não se entenderam. Atualize o SYNC nos dois.',
};

export function endingText(end: Ending) { return endings[end]; }

/** O mesmo fim, contado no computador que mostrou a tela. */
const recorded: Record<Ending, string> = {
  viewer: 'encerrada por quem via',
  local: 'encerrada aqui',
  revoked: 'permissão retirada ou vencida',
  dropped: 'a conexão caiu',
  locked: 'a tela foi bloqueada',
  captureFailed: 'a captura falhou',
  closed: 'o SYNC ou o Connect foi desligado',
  protocol: 'mensagem inválida',
};

export function usedText({ control, audio }: Pick<Permission, 'control' | 'audio'>) {
  const used = ['Viu a tela', ...(control ? ['controlou'] : []), ...(audio ? ['ouviu'] : [])];
  return used.length === 1 ? used[0] : `${used.slice(0, -1).join(', ')} e ${used.at(-1)}`;
}

export function recordText(record: SessionRecord) {
  const lasted = record.endedAtUtcMs === null ? undefined : durationText(record.endedAtUtcMs - record.startedAtUtcMs);
  return [usedText(record), ...(record.unattended ? ['sem aceite'] : []), ...(lasted ? [lasted] : []),
    // Sem fim anotado, o SYNC fechou de repente. Isso não é uma sessão aberta.
    record.ending ? recorded[record.ending] : 'fim não registrado'].join(' · ');
}

export function durationText(ms: number) {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.round(seconds / 60);
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** Ida e volta entre os dois computadores, medida durante a sessão. */
export function latencyLevel(ms: number) { return ms < 50 ? 'good' : ms < 130 ? 'fair' : 'bad'; }

export function askedText({ control, audio }: Pick<Permission, 'control' | 'audio'>) {
  const wants = ['ver a tela', ...(control ? ['controlar o mouse e o teclado'] : []), ...(audio ? ['ouvir o som'] : [])];
  return wants.length === 1 ? wants[0] : `${wants.slice(0, -1).join(', ')} e ${wants.at(-1)}`;
}

export const unattendedChoices = [
  ['1', 'Por 1 hora'], ['8', 'Por 8 horas'], ['168', 'Por 7 dias'], ['720', 'Por 30 dias'], ['always', 'Até eu desligar'],
] as const;

export function unattendedText(peer: Pick<RemotePeer, 'unattended' | 'unattendedUntilUtcMs'>, format: (at: number) => string) {
  if (!peer.unattended) return 'Desligado. Alguém daqui aceita cada pedido.';
  return peer.unattendedUntilUtcMs === null ? 'Ligado até você desligar.' : `Ligado até ${format(peer.unattendedUntilUtcMs)}.`;
}

export function stopKeys(letter: string, mac: boolean) {
  return (mac ? '⌃ ⌥ ⌘ ' : 'Ctrl + Shift + Alt + ') + letter;
}
