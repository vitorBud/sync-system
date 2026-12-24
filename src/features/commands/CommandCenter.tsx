import { useCallback, useMemo } from 'react';
import { navigation, type PanelView } from '../../components/layout/navigation';
import { deviceAvailability, projectDevices } from '../../core/connectivity';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { native } from '../../platform/window';
import { actionCount, pendingActions } from '../connect/pending';
import { useConnect } from '../connect/useConnect';
import type { DeviceEntry } from '../controls/Controls';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import type { GuideTopic } from '../guides/Guides';
import { CommandPalette, type PaletteCommand } from './CommandPalette';

const keywords: Partial<Record<PanelView, readonly string[]>> = {
  devices: ['computadores', 'connect', 'pareamento', 'acesso remoto'],
  memory: ['histórico', 'arquivos', 'projetos', 'busca compartilhada'],
  assistant: ['ia', 'chatgpt', 'perguntar', 'conversa'],
  games: ['jogos', 'steam', 'epic', 'xbox'],
  automations: ['rotinas', 'agendamento', 'horário'],
  guides: ['ajuda', 'tutorial'],
  settings: ['preferências', 'movimento', 'início com o sistema', 'atualizações'],
};

/** Monta os comandos com o estado atual do app. Os computadores usam o nome de exibição
 * revisado, o mesmo rótulo da lista de Dispositivos. */
export function CommandCenter({ onClose, onNavigate, onOpenDevices, onOpenGuide, onSearchGames, onOpenSetup }: {
  onClose: () => void;
  onNavigate: (view: PanelView) => void;
  onOpenDevices: (entry?: DeviceEntry) => void;
  onOpenGuide: (topic: GuideTopic) => void;
  onSearchGames: (query: string) => void;
  onOpenSetup: () => void;
}) {
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const pending = actionCount(pendingActions(status));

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
      ...(pending ? [{ id: 'action:pending', label: 'Revisar pendências', group: 'Ações' as const, icon: 'info' as const,
        hint: pending === 1 ? '1 aguardando' : `${pending} aguardando`, keywords: ['aguardando você', 'pedidos'],
        run: () => onOpenDevices({ type: 'connect' }) }] : []),
      { id: 'action:add', label: 'Cadastrar computador', group: 'Ações', icon: 'add', keywords: ['novo computador', 'adicionar'],
        run: () => onOpenDevices({ type: 'add' }) },
      ...(native ? [{ id: 'action:setup', label: 'Configuração inicial', group: 'Ações' as const, icon: 'settings' as const,
        keywords: ['primeiros passos', 'começar', 'assistente de configuração'], run: onOpenSetup }] : []),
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
  }, [remote, status, pending, onNavigate, onOpenDevices, onOpenGuide, onOpenSetup]);

  const extra = useCallback((query: string): PaletteCommand[] => [
    { id: 'search:games', label: `Buscar jogos por “${query}”`, group: 'Ações', icon: 'games', run: () => onSearchGames(query) },
  ], [onSearchGames]);

  return <CommandPalette commands={commands} extra={extra} onClose={onClose} />;
}
