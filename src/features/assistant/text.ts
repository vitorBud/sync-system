import type { Category, Decided, Problem, Source, ToolResult, Usage } from './api.ts';

export const categoryLabels: Record<Category, { name: string; hint: string }> = {
  devices: { name: 'Computadores', hint: 'Nomes, disponibilidade e última comunicação.' },
  files: { name: 'Arquivos', hint: 'Nomes, pasta e datas. O conteúdo nunca é lido.' },
  projects: { name: 'Projetos', hint: 'Nomes, ramo, contagem de alterações e títulos de commits.' },
  activity: { name: 'Atividade', hint: 'Aplicativos e o que estava em uso, com horários.' },
  games: { name: 'Jogos', hint: 'Nomes dos jogos instalados.' },
  transfers: { name: 'Transferências', hint: 'Nomes, tamanho e estado dos envios.' },
  storage: { name: 'Armazenamento', hint: 'Só totais da análise. Nenhum nome de arquivo.' },
};
export const categories = Object.keys(categoryLabels) as Category[];

const tools: Record<string, [running: string, done: string]> = {
  list_devices: ['Consultando os computadores', 'Consultou os computadores'],
  get_device_status: ['Consultando um computador', 'Consultou um computador'],
  search_memory: ['Buscando na Memória', 'Buscou na Memória'],
  get_recent_context: ['Consultando a atividade recente', 'Consultou a atividade recente'],
  get_storage_report: ['Consultando o armazenamento', 'Consultou o armazenamento'],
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

export type ProblemAction = 'retry' | 'settings' | 'usage' | 'new' | 'raise';
/** O que aconteceu e o próximo passo. */
export const problems: Record<Problem, { text: string; action?: ProblemAction }> = {
  cancelled: { text: 'Você parou esta resposta.', action: 'retry' },
  signedOut: { text: 'A conexão com o ChatGPT terminou. Entre de novo e repita a pergunta.', action: 'settings' },
  vaultLocked: { text: 'O cofre de senhas do sistema não respondeu. Desbloqueie a sessão e tente de novo.', action: 'retry' },
  notEligible: { text: 'O ChatGPT não permite usar o plano nesta conta, região ou espaço de trabalho. Confira a permissão do SYNC nos ajustes de uso.', action: 'usage' },
  network: { text: 'A conexão com o ChatGPT falhou. Confira a internet e tente de novo.', action: 'retry' },
  planLimit: { text: 'O limite de uso foi atingido. Pode ser o do seu plano ou o que você deu ao SYNC dentro dele.', action: 'usage' },
  rateLimited: { text: 'O ChatGPT recebeu pedidos demais desta conta. Espere um minuto e tente de novo.', action: 'retry' },
  overloaded: { text: 'O ChatGPT está indisponível agora. Tente de novo em alguns minutos.', action: 'retry' },
  modelMissing: { text: 'Este modelo não está mais disponível. Escolha outro e comece uma nova conversa.', action: 'settings' },
  tooLong: { text: 'A conversa ficou maior do que o modelo consegue ler. Comece uma nova conversa para continuar.', action: 'new' },
  lengthLimit: { text: 'A resposta passou do tamanho máximo e parou aqui. Peça a continuação ou uma versão mais curta.' },
  refused: { text: 'O modelo não respondeu a este pedido por uma regra de segurança. Reformule a pergunta.' },
  tokenLimit: { text: 'Esta conversa chegou ao limite de tokens. Libere mais uma cota ou comece outra conversa.', action: 'raise' },
  tooManySteps: { text: 'O modelo fez consultas demais sem chegar a uma resposta. Faça uma pergunta mais específica.', action: 'retry' },
  noConsent: { text: 'Você ainda não autorizou o que o ChatGPT pode receber do SYNC.', action: 'settings' },
  consentChanged: { text: 'Esta conversa tem dados que você ou o dono de outro computador deixou de autorizar. Comece uma nova conversa.', action: 'new' },
  localUnavailable: { text: 'O Ollama não respondeu neste computador. Abra o Ollama e tente de novo.', action: 'retry' },
  failed: { text: 'A resposta não chegou como esperado. Tente de novo.', action: 'retry' },
};

/** Falhas do ChatGPT em que a IA deste computador ainda consegue ajudar. */
export const needsEmergency = (problem: Problem) => [
  'signedOut', 'vaultLocked', 'notEligible', 'network', 'planLimit', 'rateLimited', 'overloaded',
].includes(problem);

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

const gigabytes = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 1 });
export const sizeText = (bytes: number) => `${gigabytes.format(bytes / 1e9)} GB`;

/** Dados enviados ao modelo, com quebras de linha para leitura. */
export function readable(content: string) {
  try { return JSON.stringify(JSON.parse(content), null, 2); } catch { return content; }
}
