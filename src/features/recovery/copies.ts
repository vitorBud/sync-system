export type StorageStore = 'memory' | 'connect';
export type StorageCopy = { id: string; schemaVersion: number; atUtcMs: number; size: number };

export const recoveryText: Record<StorageStore, { title: string; lost: string; after: string; startTitle: string; startLost: string }> = {
  memory: {
    title: 'Restaurar a Memória',
    lost: 'O que foi registrado depois dessa data deixa de aparecer.',
    after: 'A coleta volta pausada, e você decide quando continuar.',
    startTitle: 'Recomeçar a Memória',
    startLost: 'O histórico, as pastas autorizadas e as preferências da Memória recomeçam vazios, com a coleta desligada.',
  },
  connect: {
    title: 'Restaurar o Connect',
    lost: 'Pareamentos e recebimentos posteriores a essa data deixam de aparecer.',
    after: 'Os pareamentos voltam, mas o compartilhamento e o Bridge ficam desligados até você escolher de novo.',
    startTitle: 'Recomeçar o Connect',
    startLost: 'Os computadores precisam ser pareados de novo, e o Connect volta desligado.',
  },
};

const restarted: Record<string, string> = {
  activity: 'o registro de ações', assistant: 'as conversas do Assistente', automations: 'o histórico de automações',
  clipboard: 'o histórico da área de transferência', games: 'o tempo de jogo e as listas recebidas',
  storage: 'as pastas e análises do Armazenamento', workspace: 'as pastas e permissões do Workspace',
};

/** Aviso sobre os bancos que estavam danificados e recomeçaram vazios nesta abertura. */
export function restartedText(names: string[]) {
  const items = names.map(name => restarted[name] ?? 'um banco local');
  if (!items.length) return '';
  const list = items.length > 1 ? `${items.slice(0, -1).join(', ')} e ${items.at(-1)}` : items[0];
  const kept = names.some(name => name !== 'clipboard') ? ' O arquivo danificado fica guardado por 30 dias neste computador.' : '';
  return `Um arquivo local estava danificado. Recomeçou vazio: ${list}.${kept}`;
}

/** Os bancos cuja falha pode ser resolvida com uma cópia. Os outros erros pedem nova tentativa. */
export function canRecoverMemory(error: unknown) {
  const code = error && typeof error === 'object' && 'code' in error ? error.code : undefined;
  return code === 'unsupportedSchema' || code === 'invalidSchema' || code === 'database';
}
