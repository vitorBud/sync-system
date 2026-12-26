import { useCallback, useEffect, useMemo, useState } from 'react';
import { navigation, type PanelView } from '../../components/layout/navigation';
import { deviceAvailability, projectDevices } from '../../core/connectivity';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native } from '../../platform/window';
import { automationsApi, type RuleView } from '../automations/api';
import type { AutomationEntry } from '../automations/Automations';
import { clipboardApi, type Overview as ClipboardOverview } from '../clipboard/api';
import type { ClipboardEntry } from '../clipboard/Clipboard';
import { actionCount, pendingActions } from '../connect/pending';
import { useConnect } from '../connect/useConnect';
import type { DeviceEntry } from '../controls/Controls';
import { remoteApi } from '../remote/api';
import { useRemote } from '../remote/useRemote';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import type { GuideTopic } from '../guides/Guides';
import type { GamesEntry } from '../games/Games';
import type { StorageEntry } from '../storage/Storage';
import { workspaceApi, type Space } from '../workspace/api';
import type { WorkspaceEntry } from '../workspace/Workspace';
import { CommandPalette, type PaletteCommand } from './CommandPalette';

const keywords: Partial<Record<PanelView, readonly string[]>> = {
  devices: ['computadores', 'connect', 'pareamento', 'acesso remoto'],
  memory: ['histórico', 'arquivos', 'projetos', 'busca compartilhada'],
  clipboard: ['copiar e colar', 'clipboard', 'ctrl c'],
  workspace: ['projeto', 'continuar', 'sincronizar pasta', 'git', 'vs code'],
  storage: ['disco', 'espaço', 'limpeza', 'duplicados', 'lixeira'],
  games: ['jogos', 'steam', 'epic', 'xbox', 'gog', 'ubisoft', 'battle.net'],
  automations: ['rotinas', 'agendamento', 'horário'],
  guides: ['ajuda', 'tutorial'],
  settings: ['preferências', 'movimento', 'início com o sistema', 'atualizações', 'idioma', 'language', 'english'],
};

/** Monta os comandos com o estado atual do app. Os computadores usam o nome de exibição
 * revisado, o mesmo rótulo da lista de Dispositivos. */
export function CommandCenter({ onClose, onNavigate, onOpenDevices, onOpenAutomations, onOpenClipboard, onOpenStorage, onOpenWorkspace, onOpenGuide, onOpenGames, onOpenSetup }: {
  onClose: () => void;
  onNavigate: (view: PanelView) => void;
  onOpenDevices: (entry?: DeviceEntry) => void;
  onOpenAutomations: (entry: AutomationEntry) => void;
  onOpenClipboard: (entry: ClipboardEntry) => void;
  onOpenStorage: (entry: StorageEntry) => void;
  onOpenWorkspace: (entry: WorkspaceEntry) => void;
  onOpenGuide: (topic: GuideTopic) => void;
  onOpenGames: (entry: GamesEntry) => void;
  onOpenSetup: () => void;
}) {
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const { overview: access, choose } = useRemote();
  const pending = actionCount(pendingActions(status));
  const [rules, setRules] = useState<RuleView[]>([]);
  const [clipboard, setClipboard] = useState<ClipboardOverview>();
  const [spaces, setSpaces] = useState<Space[]>([]);
  useEffect(() => {
    let active = true;
    void automationsApi.overview().then(overview => { if (active) setRules(overview.rules); }).catch(() => {});
    void clipboardApi.overview().then(overview => { if (active) setClipboard(overview); }).catch(() => {});
    void workspaceApi.overview().then(overview => { if (active) setSpaces(overview.spaces); }).catch(() => {});
    return () => { active = false; };
  }, []);

  const commands = useMemo<PaletteCommand[]>(() => {
    const devices = projectDevices(remote?.settings.computers ?? [], status?.peers ?? []);
    return [
      ...navigation.map(item => ({
        id: 'view:' + item.id, label: item.label, group: 'Ir para' as const, icon: item.icon,
        keywords: keywords[item.id], run: () => onNavigate(item.id),
      })),
      { id: 'device:local', label: 'Este computador', group: 'Computadores', icon: 'devices', hint: 'Você está aqui',
        run: () => onOpenDevices({ type: 'select', id: 'local' }) },
      ...devices.map(device => ({
        id: 'device:' + device.id, label: device.label, group: 'Computadores' as const, icon: 'devices' as const,
        hint: deviceAvailability(device).label, run: () => onOpenDevices({ type: 'select', id: device.id }),
      })),
      ...devices.filter(device => device.peer?.state === 'online').map(device => ({
        id: 'send:' + device.id, label: `Enviar arquivos para ${device.label}`, group: 'Ações' as const, icon: 'send' as const,
        keywords: ['transferir', 'pasta', 'mandar'], run: () => onOpenDevices({ type: 'select', id: device.id }),
      })),
      // Só abre a confirmação do pedido. Nada é enviado por aqui.
      ...devices.flatMap(device => device.peer?.state === 'online' ? [{ id: 'screen:' + device.id, label: `Ver a tela de ${device.label}`,
        group: 'Ações' as const, icon: 'eye' as const, keywords: ['acesso remoto', 'controlar'],
        run: () => choose({ fingerprint: device.peer!.fingerprint, label: device.label }) }] : []),
      // Abre o percurso para a pessoa começar. Um Mac pareado fica só na Biblioteca.
      ...devices.flatMap(device => device.peer && device.computer && device.computer.kind !== 'mac' ? [{ id: 'play:' + device.id, label: `Jogar em ${device.label}`,
        group: 'Ações' as const, icon: 'games' as const, keywords: ['pc gamer', 'despertar', 'ligar', 'jogos'],
        run: () => onOpenGames({ type: 'play', fingerprint: device.peer!.fingerprint }) }] : []),
      ...(access?.active ? [{ id: 'screen:stop', label: 'Encerrar o acesso à sua tela', group: 'Ações' as const, icon: 'eyeOff' as const,
        hint: 'Sessão aberta', keywords: ['parar', 'acesso remoto', 'desconectar'], run: () => void remoteApi.stop().catch(() => {}) }] : []),
      ...(clipboard?.enabled && !clipboard.paused ? [{ id: 'clipboard:send', label: 'Enviar área de transferência', group: 'Ações' as const,
        icon: 'clipboard' as const, keywords: ['copiar', 'colar', 'mandar texto'], run: () => onOpenClipboard({ type: 'send' }) }] : []),
      ...(clipboard && (clipboard.enabled || clipboard.history) ? [{ id: 'clipboard:pause', group: 'Ações' as const, icon: 'clipboard' as const,
        label: clipboard.paused ? 'Retomar área de transferência' : 'Pausar área de transferência', keywords: ['parar', 'copiar'],
        run: () => onOpenClipboard({ type: clipboard.paused ? 'resume' : 'pause' }) }] : []),
      ...(pending ? [{ id: 'action:pending', label: 'Revisar pendências', group: 'Ações' as const, icon: 'info' as const,
        hint: pending === 1 ? '1 aguardando' : `${pending} aguardando`, keywords: ['aguardando você', 'pedidos'],
        run: () => onOpenDevices({ type: 'connect' }) }] : []),
      { id: 'action:add', label: 'Cadastrar computador', group: 'Ações', icon: 'add', keywords: ['novo computador', 'adicionar'],
        run: () => onOpenDevices({ type: 'add' }) },
      ...(native ? [{ id: 'action:setup', label: 'Configuração inicial', group: 'Ações' as const, icon: 'settings' as const,
        keywords: ['primeiros passos', 'começar', 'assistente de configuração'], run: onOpenSetup }] : []),
      ...(native ? [{ id: 'action:automation', label: 'Nova automação', group: 'Ações' as const, icon: 'automations' as const,
        keywords: ['regra', 'rotina', 'gatilho'], run: () => onOpenAutomations({ type: 'create' }) }] : []),
      // Só lê. A limpeza fica na tela, com a prévia e a confirmação.
      ...(native ? [{ id: 'action:storage', label: 'Analisar o armazenamento', group: 'Ações' as const, icon: 'storage' as const,
        keywords: ['disco cheio', 'espaço', 'duplicados', 'pastas'], run: () => onOpenStorage({ type: 'analyze' }) },
      // Leva ao botão. A leitura do disco só começa quando a pessoa o aperta.
      { id: 'action:sweep', label: 'Liberar espaço nos discos', group: 'Ações' as const, icon: 'storage' as const,
        keywords: ['lixo', 'limpar', 'limpeza', 'apagar', 'cache', 'temporários', 'disco cheio'], run: () => onOpenStorage({ type: 'sweep' }) }] : []),
      ...(native ? [{ id: 'action:games', label: 'Atualizar a biblioteca de jogos', group: 'Ações' as const, icon: 'games' as const,
        keywords: ['procurar jogos', 'instalados'], run: () => onOpenGames({ type: 'refresh' }) }] : []),
      // Abre só a pasta, os aplicativos e as páginas que a pessoa escolheu neste computador.
      ...spaces.map(space => ({ id: 'workspace:' + space.id, label: 'Reabrir a sessão de ' + maskedText(space.name), group: 'Ações' as const,
        icon: 'workspace' as const, keywords: ['continuar', 'projeto', 'vs code'], run: () => onOpenWorkspace({ type: 'reopen', id: space.id }) })),
      ...(native ? [{ id: 'action:workspace', label: 'Adicionar projeto ao Workspace', group: 'Ações' as const, icon: 'workspace' as const,
        keywords: ['sincronizar pasta', 'novo projeto'], run: () => onOpenWorkspace({ type: 'add' }) }] : []),
      // Só as que a pessoa criou para pedir. As sensíveis abrem a confirmação na tela de Automações.
      ...rules.filter(rule => rule.trigger.type === 'manual').map(rule => ({
        id: 'automation:' + rule.id, label: 'Executar ' + maskedText(rule.name), group: 'Ações' as const, icon: 'automations' as const,
        hint: rule.sensitive.length ? 'Pede confirmação' : undefined, keywords: ['automação', 'rotina'],
        run: () => onOpenAutomations({ type: 'run', id: rule.id }),
      })),
      { id: 'action:hide', label: 'Ocultar dados sensíveis', group: 'Ações', icon: 'eyeOff', keywords: ['privacidade', 'esconder'],
        run: hideSensitiveValues },
      { id: 'action:updates', label: 'Verificar atualizações', group: 'Ações', icon: 'updates', keywords: ['nova versão'],
        run: () => onNavigate('settings') },
      { id: 'guide:remote', label: 'Acesso remoto com RustDesk', group: 'Tutoriais', icon: 'guides', keywords: ['rustdesk', 'controle'],
        run: () => onOpenGuide('remote') },
      { id: 'guide:wol', label: 'Despertar pela rede (Wake-on-LAN)', group: 'Tutoriais', icon: 'guides', keywords: ['ligar', 'acordar', 'wol'],
        run: () => onOpenGuide('wol') },
      { id: 'guide:games', label: 'Configurar a biblioteca de jogos', group: 'Tutoriais', icon: 'guides', keywords: ['jogos'],
        run: () => onOpenGuide('games') },
    ];
  }, [remote, status, pending, rules, clipboard, spaces, access, choose, onNavigate, onOpenDevices, onOpenAutomations, onOpenClipboard, onOpenStorage, onOpenGames, onOpenWorkspace, onOpenGuide, onOpenSetup]);

  const extra = useCallback((query: string): PaletteCommand[] => [
    { id: 'search:games', label: `Buscar jogos por “${query}”`, group: 'Ações', icon: 'games', run: () => onOpenGames({ type: 'search', query }) },
  ], [onOpenGames]);

  return <CommandPalette commands={commands} extra={extra} onClose={onClose} />;
}
