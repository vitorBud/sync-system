// Central de comandos: busca e ordenação, sem React, para teste direto no Node.
// Só reúne ações seguras: navegar, abrir guias, buscar, ocultar dados sensíveis, pedir uma
// automação que a própria pessoa criou para execução manual, enviar ou pausar a área de
// transferência com o compartilhamento ligado e encerrar o acesso de alguém à tela daqui.
// Ações com efeito externo, como despertar ou acessar, continuam nas telas próprias,
// com a confirmação delas.

export type CommandGroup = 'Ir para' | 'Computadores' | 'Ações' | 'Tutoriais';

export type Command = {
  id: string;
  label: string;
  group: CommandGroup;
  /** Texto curto à direita, como o estado do computador. */
  hint?: string;
  /** Outras palavras que encontram o comando. */
  keywords?: readonly string[];
  run: () => void;
};

/** Minúsculas, sem acentos e com espaços simples. */
export function normalize(text: string) {
  return text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/\s+/g, ' ').trim();
}

/** Pontuação de um texto para a busca. Começo de palavra vale mais que meio de palavra;
 * letras em sequência espalhada valem pouco. Zero quando não encontra. */
function score(text: string, query: string) {
  const target = normalize(text);
  if (!query) return 1;
  if (target === query) return 100;
  if (target.startsWith(query)) return 80;
  const words = target.split(' ');
  if (words.some(word => word.startsWith(query))) return 60;
  if (target.includes(query)) return 40;
  // Todas as palavras da busca aparecem como começo de alguma palavra: "conf mov".
  const parts = query.split(' ');
  if (parts.length > 1 && parts.every(part => words.some(word => word.startsWith(part)))) return 50;
  // Abreviação curta com as letras na ordem, como "cfg" em "configurações". Só para até
  // quatro letras com a mesma inicial: buscas longas assim encontram quase tudo.
  if (query.length > 4 || query.includes(' ') || target[0] !== query[0]) return 0;
  let index = 0;
  for (const letter of target) {
    if (letter === query[index]) index++;
    if (index === query.length) return 10;
  }
  return 0;
}

/** Comandos que combinam com a busca, do melhor para o pior. Empates mantêm a ordem original,
 * que agrupa por tipo. */
export function rankCommands(commands: readonly Command[], query: string) {
  const wanted = normalize(query);
  return commands
    .map((command, order) => ({
      command,
      order,
      score: Math.max(score(command.label, wanted), ...(command.keywords ?? []).map(word => score(word, wanted) * 0.9)),
    }))
    .filter(item => item.score > 0)
    .sort((a, b) => b.score - a.score || a.order - b.order)
    .map(item => item.command);
}

/** Atalho do sistema para abrir a central. */
export function isPaletteShortcut(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>, mac: boolean) {
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  return modifier && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k';
}
