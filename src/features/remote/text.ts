// Textos do acesso remoto, sem React, para teste direto no Node.
import { listed } from '../../i18n/language.ts';
import type { Answer, Ending, GuardState, Permission, RemotePeer, SessionRecord } from './api';

type Refusal = Exclude<Answer, { result: 'started' }>;

const answers: Record<Exclude<Refusal['result'], 'wrongPassword' | 'passwordPaused'>, string> = {
  passwordOff: 'O outro computador não está aceitando senha. Nele, ligue Entrar com senha em Dispositivos, ou peça sem senha para alguém de lá aceitar.',
  notAllowed: 'O outro computador ainda não permite. Nele, abra o SYNC em Dispositivos, escolha este computador e ligue Ver esta tela.',
  declined: 'O pedido foi recusado no outro computador.',
  expired: 'Ninguém respondeu no outro computador. Peça de novo quando houver alguém lá.',
  busy: 'O outro computador já está em uma sessão ou com outro pedido aberto. Tente de novo em instantes.',
  locked: 'A tela do outro computador está bloqueada. Alguém precisa desbloquear lá. Num Windows, a opção Tela de login e avisos do Windows evita isso.',
  needsScreenPermission: 'O macOS do outro computador ainda não deixa o SYNC gravar a tela. Nele, abra o SYNC em Este computador e permita.',
  unsupported: 'O outro computador não consegue mostrar a tela com esta versão do sistema.',
  unsafe: 'O outro computador não conseguiu mostrar o aviso de sessão, então nada foi compartilhado. Reinicie o SYNC nele.',
};

export function answerText(answer: Refusal) {
  if (answer.result === 'wrongPassword') return answer.left === 1 ? 'Senha errada. Mais um erro e o outro computador para de testar senhas por 15 minutos.'
    : `Senha errada. Depois de mais ${answer.left} erros, o outro computador para de testar senhas por 15 minutos.`;
  if (answer.result === 'passwordPaused') return `Houve senhas erradas demais, e o outro computador parou de testar senhas. Tente de novo em ${answer.minutes} min.`;
  return answers[answer.result];
}

/** Por que a imagem parou, para quem estava vendo. */
const endings: Record<Ending, string> = {
  viewer: 'Você encerrou a sessão.',
  local: 'A sessão foi encerrada no outro computador.',
  revoked: 'O outro computador retirou a permissão ou trocou a senha, ou o prazo acabou.',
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
  return listed(used);
}

export function recordText(record: SessionRecord) {
  const lasted = record.endedAtUtcMs === null ? undefined : durationText(record.endedAtUtcMs - record.startedAtUtcMs);
  return [usedText(record), ...(record.unattended ? ['com senha'] : []), ...(lasted ? [lasted] : []),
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
  return listed(wants);
}

export const unattendedChoices = [
  ['1', 'Por 1 hora'], ['8', 'Por 8 horas'], ['168', 'Por 7 dias'], ['720', 'Por 30 dias'], ['always', 'Até eu desligar'],
] as const;

export function unattendedText(peer: Pick<RemotePeer, 'unattended' | 'unattendedUntilUtcMs'>, format: (at: number) => string) {
  if (!peer.unattended) return 'Desligado. Alguém daqui aceita cada pedido.';
  return peer.unattendedUntilUtcMs === null ? 'Ligado até você desligar.' : `Ligado até ${format(peer.unattendedUntilUtcMs)}.`;
}

/** O que o serviço do Windows faz por este par agora. */
export function guardText(guard: GuardState, fingerprint: string) {
  const peer = guard.peers.find(item => item.fingerprint === fingerprint);
  if (guard.installed && !guard.responding) return 'O serviço está instalado, mas não respondeu. Até ele responder, a tela bloqueada não aparece.';
  if (!peer) return 'Desligado. Com a tela bloqueada, ninguém entra, e os avisos do Windows não aparecem.';
  if (!peer.current) return 'O serviço ainda permite menos do que você ligou acima. Até atualizar, a tela de login pode aparecer sem aceitar o mouse e o teclado.';
  if (guard.outdated) return 'Ligado, com o serviço de uma versão anterior do SYNC. Atualize quando puder.';
  return 'Ligado. Funciona com a tela bloqueada e antes de alguém entrar no Windows.';
}

/** Tentativas erradas, para quem está neste computador perceber. */
export function failuresText(peer: Pick<RemotePeer, 'passwordFailures' | 'passwordPausedUntilUtcMs'>, format: (at: number) => string) {
  if (peer.passwordPausedUntilUtcMs !== null) return `Houve senhas erradas demais. Nenhuma senha é testada até ${format(peer.passwordPausedUntilUtcMs)}. Se não foi você, desligue a entrada com senha.`;
  if (!peer.passwordFailures) return '';
  return peer.passwordFailures === 1 ? 'Houve 1 senha errada desde o último acesso.' : `Houve ${peer.passwordFailures} senhas erradas desde o último acesso.`;
}

/** O mesmo que o Rust confere antes de guardar, para avisar durante a digitação. */
export function passwordProblem(password: string, again: string) {
  const letters = [...password.normalize('NFC')];
  if (letters.length < 10) return 'Use pelo menos 10 caracteres.';
  if (letters.length > 128) return 'Use no máximo 128 caracteres.';
  if (new Set(letters).size < 5 || /12345|54321|qwert|asdfg|senha|passw/i.test(password)) return 'Esta senha é fácil de adivinhar. Uma frase curta com um número funciona bem.';
  return password === again ? '' : 'As duas senhas ainda não são iguais.';
}

export function stopKeys(letter: string, mac: boolean) {
  return (mac ? '⌃ ⌥ ⌘ ' : 'Ctrl + Shift + Alt + ') + letter;
}
