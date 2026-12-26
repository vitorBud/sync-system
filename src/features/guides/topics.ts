import type { PanelView } from '../../components/layout/navigation';

/** Os assuntos ficam separados do conteúdo porque a central de comandos os lista desde a abertura. */
export const guideTopics = [
  { id: 'start', title: 'Primeiros passos', group: 'Começar', keywords: ['parear', 'pareamento', 'conectar computadores', 'connect'] },
  { id: 'privacy', title: 'Privacidade e permissões', group: 'Começar', keywords: ['segurança', 'dados', 'revogar'] },
  { id: 'send', title: 'Enviar arquivos e pastas', group: 'Entre computadores', keywords: ['transferir', 'transferência'] },
  { id: 'screen', title: 'Ver e controlar outra tela', group: 'Entre computadores', keywords: ['acesso remoto', 'controle'] },
  { id: 'remote', title: 'Acesso remoto com RustDesk', group: 'Entre computadores', keywords: ['rustdesk', 'controle'] },
  { id: 'wol', title: 'Despertar um computador', group: 'Entre computadores', keywords: ['ligar', 'acordar', 'wol', 'wake-on-lan', 'sync bridge'] },
  { id: 'away', title: 'Usar fora de casa', group: 'Entre computadores', keywords: ['vpn', 'internet', 'relay', 'servidor'] },
  { id: 'clipboard', title: 'Copiar aqui e colar lá', group: 'Entre computadores', keywords: ['área de transferência', 'clipboard'] },
  { id: 'workspace', title: 'Continuar um projeto', group: 'Entre computadores', keywords: ['workspace', 'sincronizar pasta', 'git'] },
  { id: 'memory', title: 'Encontrar o que você fez', group: 'Neste computador', keywords: ['memória', 'busca', 'histórico', 'pastas'] },
  { id: 'storage', title: 'Liberar espaço', group: 'Neste computador', keywords: ['disco cheio', 'lixo', 'limpeza', 'armazenamento'] },
  { id: 'games', title: 'Reunir meus jogos', group: 'Neste computador', keywords: ['biblioteca', 'steam', 'jogar lá'] },
  { id: 'automations', title: 'Criar uma automação', group: 'Neste computador', keywords: ['regra', 'rotina', 'horário'] },
  { id: 'help', title: 'Resolver problemas', group: 'Ajuda', keywords: ['erro', 'atualizar', 'não aparece', 'não conecta', 'restaurar'] },
] as const;

export type GuideTopic = typeof guideTopics[number]['id'];

export interface Guide {
  subtitle: string;
  needs: string[];
  steps: { title: string; detail: string }[];
  tip: string;
  target: PanelView | 'setup';
  action: string;
}
