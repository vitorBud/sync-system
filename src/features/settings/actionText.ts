export type ActionEntry = { id: number; atUtcMs: number; title: string; origin: string; result: string };

export const actionOrigins: Record<string, string> = {
  interface: 'Pedido por você',
  automation: 'Automação',
  assistant: 'Assistente',
};

/** "Solicitada" quer dizer que o pedido saiu, sem confirmação do efeito. */
export const actionResults: Record<string, string> = {
  started: 'Sem resultado',
  completed: 'Concluída',
  requested: 'Solicitada',
  refused: 'Recusada',
  cancelled: 'Cancelada',
  failed: 'Falhou',
};
