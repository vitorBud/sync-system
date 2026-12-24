export type StorageStore = 'memory' | 'connect';
export type StorageCopy = { id: string; schemaVersion: number; atUtcMs: number; size: number };

export const recoveryText: Record<StorageStore, { title: string; lost: string; after: string }> = {
  memory: {
    title: 'Restaurar a Memória',
    lost: 'O que foi registrado depois dessa data deixa de aparecer.',
    after: 'A coleta volta pausada, e você decide quando continuar.',
  },
  connect: {
    title: 'Restaurar o Connect',
    lost: 'Pareamentos e recebimentos posteriores a essa data deixam de aparecer.',
    after: 'Os pareamentos voltam, mas o compartilhamento e o Bridge ficam desligados até você escolher de novo.',
  },
};

/** Os bancos cuja falha pode ser resolvida com uma cópia. Os outros erros pedem nova tentativa. */
export function canRecoverMemory(error: unknown) {
  const code = error && typeof error === 'object' && 'code' in error ? error.code : undefined;
  return code === 'unsupportedSchema' || code === 'invalidSchema' || code === 'database';
}
