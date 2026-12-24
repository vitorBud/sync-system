import type { Category, Decided, Problem, ProviderId, Source, ToolResult, Usage } from './api.ts';

export const providerLabels: Record<ProviderId, { name: string; place: string; hint: string }> = {
  ollama: { name: 'Ollama', place: 'Neste computador', hint: 'Um modelo instalado aqui. Nada sai do computador.' },
  anthropic: { name: 'Claude', place: 'API da Anthropic', hint: 'Usa a sua chave de API, cobrada por uso.' },
  openai: { name: 'OpenAI', place: 'API da OpenAI', hint: 'Usa a sua chave de API, cobrada por uso.' },
};

export const categoryLabels: Record<Category, { name: string; hint: string }> = {
  devices: { name: 'Computadores', hint: 'Nomes, disponibilidade e última comunicação.' },
  files: { name: 'Arquivos', hint: 'Nomes, pasta e datas. O conteúdo nunca é lido.' },
  projects: { name: 'Projetos', hint: 'Nomes, ramo, contagem de alterações e títulos de commits.' },
  activity: { name: 'Atividade', hint: 'Aplicativos e o que estava em uso, com horários.' },
  games: { name: 'Jogos', hint: 'Nomes dos jogos instalados.' },
  transfers: { name: 'Transferências', hint: 'Nomes, tamanho e estado dos envios.' },
};
export const categories = Object.keys(categoryLabels) as Category[];

const tools: Record<string, [running: string, done: string]> = {
  list_devices: ['Consultando os computadores', 'Consultou os computadores'],
  get_device_status: ['Consultando um computador', 'Consultou um computador'],
  search_memory: ['Buscando na Memória', 'Buscou na Memória'],
  get_recent_context: ['Consultando a atividade recente', 'Consultou a atividade recente'],
  get_project_status: ['Consultando um projeto', 'Consultou um projeto'],
  get_project_time: ['Estimando o tempo do projeto', 'Estimou o tempo do projeto'],
  list_uncommitted_projects: ['Conferindo os projetos no Git', 'Conferiu os projetos no Git'],
  get_transfer_status: ['Consultando as transferências', 'Consultou as transferências'],
  search_games: ['Buscando jogos', 'Buscou jogos'],
  request_file: ['Preparando um pedido de arquivo', 'Propôs um pedido de arquivo'],
  request_wake: ['Preparando um pedido para ligar', 'Propôs ligar um computador'],
  open_remote_access: ['Preparando o acesso remoto', 'Propôs abrir o acesso remoto'],
  launch_game: ['Preparando a abertura do jogo', 'Propôs abrir um jogo'],
  propose_automation: ['Preparando uma automação', 'Propôs uma automação'],
};
export const runningText = (tool: string) => (tools[tool]?.[0] ?? 'Consultando o SYNC') + '…';
export function doneText(result: Pick<ToolResult, 'tool' | 'error' | 'decided'>) {
  const text = tools[result.tool]?.[1] ?? 'Tentou usar uma ferramenta que não existe';
  return result.error && !result.decided ? text + ', sem resultado' : text;
}

export type ProblemAction = 'retry' | 'providers' | 'new' | 'raise';
/** O que aconteceu e o próximo passo. */
export const problems: Record<Problem, { text: string; action?: ProblemAction }> = {
  cancelled: { text: 'Você parou esta resposta.', action: 'retry' },
  keyMissing: { text: 'Não há uma chave de API disponível para este provedor. Salve a chave em Provedores e tente de novo.', action: 'providers' },
  keyRefused: { text: 'O provedor recusou a chave de API. Confira se ela ainda está ativa e salve outra, se for preciso.', action: 'providers' },
  network: { text: 'A conexão com o provedor falhou. Confira a internet e tente de novo.', action: 'retry' },
  quota: { text: 'A conta deste provedor está sem crédito ou passou do limite de gasto. Confira a cobrança na página dele e tente de novo.', action: 'retry' },
  rateLimited: { text: 'O provedor recebeu pedidos demais desta conta. Espere um minuto e tente de novo.', action: 'retry' },
  overloaded: { text: 'O provedor está sobrecarregado agora. Tente de novo em alguns minutos.', action: 'retry' },
  modelMissing: { text: 'Este modelo não está mais disponível para a sua conta. Escolha outro em Provedores e comece uma nova conversa.', action: 'providers' },
  tooLong: { text: 'A conversa ficou maior do que o modelo consegue ler. Comece uma nova conversa para continuar.', action: 'new' },
  lengthLimit: { text: 'A resposta passou do tamanho máximo e parou aqui. Peça a continuação ou uma versão mais curta.' },
  refused: { text: 'O modelo não respondeu a este pedido por uma regra de segurança do provedor. Reformule a pergunta.' },
  tokenLimit: { text: 'Esta conversa chegou ao limite de tokens. Libere mais uma cota ou comece outra conversa.', action: 'raise' },
  tooManySteps: { text: 'O modelo fez consultas demais sem chegar a uma resposta. Faça uma pergunta mais específica.', action: 'retry' },
  noConsent: { text: 'Este provedor não está autorizado a receber dados. Revise a autorização em Provedores.', action: 'providers' },
  consentChanged: { text: 'Esta conversa tem dados que você ou o dono de outro computador deixou de autorizar. Comece uma nova conversa.', action: 'new' },
  localUnavailable: { text: 'O Ollama não respondeu neste computador. Abra o Ollama e tente de novo.', action: 'retry' },
  failed: { text: 'O provedor não respondeu como esperado. Tente de novo.', action: 'retry' },
};

export function decisionText({ decision, failed, message }: Decided) {
  if (decision === 'approved') return message ?? (failed ? 'O pedido não foi feito.' : 'Pedido enviado.');
  return decision === 'declined' ? 'Você recusou. Nada foi feito.'
    : decision === 'expired' ? 'O prazo de confirmação terminou. Nada foi feito.'
    : 'A resposta foi interrompida. Nada foi feito.';
}

/** Se o dado foi lido agora, observado antes ou recebido de outro computador. */
export function originText(source: Source, format: (value: number) => string) {
  if (source.target.kind === 'device') {
    if (source.live) return 'Respondendo na hora da pergunta';
    return source.atUtcMs ? `Visto em ${format(source.atUtcMs)}` : 'Sem comunicação registrada';
  }
  if (source.copiedAtUtcMs) return `Cópia recebida em ${format(source.copiedAtUtcMs)}`;
  if (source.live) return 'Lido na hora da pergunta';
  return source.atUtcMs ? `Registrado em ${format(source.atUtcMs)}` : 'Registro local';
}

const compact = new Intl.NumberFormat('pt-BR', { notation: 'compact', maximumFractionDigits: 1 });
export const tokensText = (value: number) => compact.format(value);
export const usedTokens = (usage: Usage) => usage.input + usage.output;

export function countdown(ms: number) {
  const seconds = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** Dados enviados ao modelo, com quebras de linha para leitura. */
export function readable(content: string) {
  try { return JSON.stringify(JSON.parse(content), null, 2); } catch { return content; }
}
