import { invoke } from '../../platform/invoke.ts';

export const peerLabels = {
  paired: 'Pareado', connecting: 'Conectando…', online: 'SYNC online',
  offline: 'Sem comunicação recente', reconnecting: 'Reconectando…', identityChanged: 'Verifique a identidade',
  trustRevoked: 'Pareamento revogado na origem',
} as const;

export type Peer = {
  deviceId: string;
  fingerprint: string; previousFingerprint?: string | null; name: string; lastSeenAtUtcMs: number | null;
  state: keyof typeof peerLabels;
  route?: 'local' | 'private' | 'direct' | 'relay' | 'internet' | null;
  privateEndpoint?: string | null;
  internet?: PeerInternet;
  operationsReady?: boolean;
  updateRequired?: boolean;
  syncing: boolean;
  sync: SyncDiagnostics;
};
/** `allowed` é a escolha deste computador. `server` é o que o outro usa, quando ele também permitiu. */
export type PeerInternet = { allowed: boolean; state: 'off' | 'waiting' | 'otherServer' | 'ready'; server: string | null };
export type Internet = {
  enabled: boolean; server: string | null; id: string | null;
  state: 'off' | 'paused' | 'connecting' | 'ready' | 'refused' | 'unreachable' | 'failed';
};
export const internetText: Record<Internet['state'], string> = {
  off: 'Desligada neste computador.',
  paused: 'Volta quando o Connect estiver ativo.',
  connecting: 'Conectando ao servidor…',
  ready: 'O servidor respondeu.',
  refused: 'O servidor não aceitou este computador. Atualize a lista de quem pode usar o servidor.',
  unreachable: 'O servidor não respondeu. Confira o endereço e se ele está ligado. O SYNC continua tentando.',
  failed: 'Não foi possível ligar. O SYNC tenta de novo em alguns minutos. Para tentar agora, desligue e ligue.',
};
export function peerInternetText(peer: PeerInternet, own: Internet) {
  if (!peer.allowed) return peer.state === 'waiting' ? 'Desligada para este computador.'
    : 'O outro computador já permite. Ligue aqui para usar.';
  if (!own.server) return 'Falta configurar o servidor em Este computador.';
  if (!own.enabled) return 'Falta ligar a conexão pela internet em Este computador.';
  return peer.state === 'ready' ? 'Pronta. Entra em uso quando a rede local e a rede privada não respondem.'
    : peer.state === 'otherServer' ? 'O outro computador usa outro servidor. Os dois precisam usar o mesmo.'
    : 'Falta permitir no outro computador. Depois, deixe os dois na mesma rede por alguns segundos.';
}
export type SyncDiagnostics = {
  state: 'paused' | 'queued' | 'syncing' | 'error' | 'synced' | 'waiting';
  lastSuccessAtUtcMs: number | null; sentRecords: number; receivedRecords: number;
  receivedFiles: number; sharedFiles: number; fileLimit: number; receiveError: string | null; exportError: string | null;
  shareGap: ShareGap | null;
};
export type Nearby = { fingerprint: string; name: string; compatible: boolean };
export type Pairing = { id: string; name: string; incoming: boolean; expiresAtUtcMs: number; confirmed: boolean };
export const transferLabels = {
  awaitingDestination: 'Aguardando seu aceite', waitingForAcceptance: 'Aguardando aceite no destino',
  queued: 'Na fila', connecting: 'Conectando…', checking: 'Conferindo o que já chegou…', paused: 'Pausada',
  streaming: 'Transferindo', complete: 'Concluído', partial: 'Concluído com itens de fora',
  cancelled: 'Cancelado', declined: 'Recusado', sourceChanged: 'O arquivo mudou na origem',
  insufficientSpace: 'Espaço insuficiente no destino', invalidFile: 'Arquivo ou destino inválido',
  fileTooLarge: 'O disco de destino não aceita um arquivo deste tamanho',
  expired: 'Oferta expirada', interrupted: 'Transferência interrompida',
} as const;
export type Transfer = {
  id: string; peerName: string; name: string; incoming: boolean; bytes: number; size: number;
  state: keyof typeof transferLabels; bytesPerSecond: number; atUtcMs: number; saved: boolean;
  /** Arquivos e pastas vazias do envio. */
  items: number; itemsDone: number; skipped: number; resumable: boolean; canRetry: boolean;
};
/** `items` é zero quando a pessoa fecha o seletor sem escolher nada. */
export type Queued = { items: number; ignored: number };
export type FileRequest = { id: string; title: string; peerName: string; expiresAtUtcMs?: number };
export type RouteOffer = { id: string; peerName: string; expiresAtUtcMs: number };
export type RouteTest = 'ready' | 'readyDirect' | 'readyRelay' | 'notConfigured' | 'noAnswer' | 'wrongComputer' | 'notAuthorized';
export const routeTestText: Record<RouteTest, string> = {
  ready: 'O outro computador respondeu pela rede privada. A rota está pronta para usar fora de casa.',
  readyDirect: 'O outro computador respondeu direto pela internet.',
  readyRelay: 'O outro computador respondeu pelo seu servidor.',
  notConfigured: 'Esta rota ainda não tem um endereço.',
  noAnswer: 'O outro computador não respondeu por esta rota. Confira se ele está ligado e, na rede privada, se a VPN está conectada nos dois. No Windows, permita o SYNC no firewall para essa rede.',
  wrongComputer: 'Outro computador respondeu nesse endereço. Configure a rota de novo.',
  notAuthorized: 'O outro computador respondeu, mas a rota não está configurada lá. Faça a configuração de novo.',
};
export type ConnectStatus = {
  enabled: boolean; active: boolean; localName: string; address: string | null;
  discoveryAvailable: boolean; nearby: Nearby[]; peers: Peer[]; pairings: Pairing[]; issue: string | null; sharedRevision: number;
  pairingConnecting: boolean;
  transfers: Transfer[]; transferHistory: Transfer[];
  fileRequests: FileRequest[];
  routeOffers?: RouteOffer[];
  /** `kept`: a Memória foi recriada e o Connect manteve a identidade. `lost`: a chave não abre. */
  identity?: 'current' | 'kept' | 'lost';
  privateListener?: string | null;
  privateListenerReady?: boolean;
  privateListenerIssue?: string | null;
  internet?: Internet;
};

export type BridgeTarget = { fingerprint: string; mac: string; broadcast: string; requesters: string[] };
export type BridgeStatus = { enabled: boolean; keepAwake: boolean; link: string | null; links: { id: string; label: string }[]; targets: BridgeTarget[]; history: {
  id: string; requester: string; target: string; atUtcMs: number; result: 'received' | 'sent' | 'failed';
}[] };
export type BridgeAvailability = 'ready' | 'denied' | 'noLocalLink' | 'ambiguousLink';
export type WakeReceipt = { received: boolean; outcome: 'sent' | 'denied' | 'noLocalLink' | 'duplicate' | 'rateLimited' | 'failed' | 'unconfirmed' | 'ambiguousLink' | 'clockSkew' };

export const shareLabels = {
  files: 'Metadados de arquivos', projects: 'Projetos', applications: 'Aplicativos instalados',
  device: 'Hardware', games: 'Biblioteca de jogos', activities: 'Sessões de uso resumidas',
  git: 'Git · branch e hash', continuity: 'Continuidade digital',
} as const;
export type ShareCategory = keyof typeof shareLabels;
export const shareGapLabels = {
  memoryOff: 'A Memória está desativada. Ative para voltar a compartilhar.',
  sourceChanged: 'Uma fonte escolhida mudou ou está indisponível. Revise as permissões de compartilhamento.',
  noFolder: 'Nenhuma pasta foi escolhida, então nenhum arquivo é compartilhado.',
  noProject: 'Nenhum projeto foi escolhido, então nenhum projeto é compartilhado.',
} as const;
export type ShareGap = keyof typeof shareGapLabels;
export type ShareScope = { id: string; authorizedAtUtcMs: number };
export type ShareGrant = { categories: ShareCategory[]; folders: ShareScope[]; projects: ShareScope[] };
export const projectCategories: readonly ShareCategory[] = ['projects', 'git', 'continuity'];
export function grantGap(grant: ShareGrant): 'noFolder' | 'noProject' | null {
  if (grant.categories.includes('files') && !grant.folders.length) return 'noFolder';
  if (grant.categories.some(category => projectCategories.includes(category)) && !grant.projects.length) return 'noProject';
  return null;
}
export function withoutReceivedFiles(peers: readonly Peer[], fingerprint: string | null) {
  return peers.flatMap((peer, index) => (!fingerprint || peer.fingerprint === fingerprint) &&
    peer.sync.lastSuccessAtUtcMs !== null && peer.sync.receivedFiles === 0 ? [index + 1] : []);
}
export type ShareChoice = { scope: ShareScope; label: string };
export type ShareChoices = { folders: ShareChoice[]; projects: ShareChoice[] };
export type SharedHit = {
  fingerprint: string; name: string; syncedAtUtcMs: number;
  item: { id: string; category: ShareCategory; title: string; detail: string | null; observedAtUtcMs: number; revision: number };
};
export type SharedPage = { hits: SharedHit[]; nextOffset: number | null };

export const connectApi = {
  status: () => invoke<ConnectStatus>('connect_status'),
  setPrivateListener: (endpoint: string | null) => invoke<void>('connect_set_private_listener', { endpoint }),
  setPrivateEndpoint: (fingerprint: string, endpoint: string | null) => invoke<void>('connect_set_private_endpoint', { fingerprint, endpoint }),
  routeSuggestions: () => invoke<string[]>('connect_route_suggestions'),
  offerRoute: (fingerprint: string, endpoint: string) => invoke<boolean>('connect_offer_route', { fingerprint, endpoint }),
  answerRoute: (offerId: string, endpoint: string | null) => invoke<boolean>('connect_answer_route', { offerId, endpoint }),
  testRoute: (fingerprint: string, internet = false) => invoke<RouteTest>('connect_test_route', { fingerprint, internet }),
  /** Só depois do aceite na tela que mostra o que o servidor recebe. */
  setInternetServer: (server: string) => invoke<void>('connect_set_internet_server', { server, accepted: true }),
  forgetInternetServer: () => invoke<void>('connect_set_internet_server', { server: null, accepted: false }),
  usePeerServer: (fingerprint: string) => invoke<void>('connect_use_peer_server', { fingerprint, accepted: true }),
  enableInternet: (enabled: boolean) => invoke<void>('connect_enable_internet', { enabled }),
  allowInternet: (fingerprint: string, allowed: boolean) => invoke<void>('connect_allow_internet', { fingerprint, allowed }),
  internetAccessList: () => invoke<string>('connect_internet_access_list'),
  bridgeStatus: () => invoke<BridgeStatus>('connect_bridge_status'),
  enableBridge: (enabled: boolean) => invoke<void>('connect_enable_bridge', { enabled }),
  bridgeOptions: (keepAwake: boolean, link: string | null) => invoke<void>('connect_bridge_options', { keepAwake, link }),
  saveBridgeTarget: (target: BridgeTarget) => invoke<void>('connect_save_bridge_target', { target }),
  removeBridgeTarget: (target: string) => invoke<void>('connect_remove_bridge_target', { target }),
  checkBridge: (relay: string, target: string) => invoke<BridgeAvailability>('connect_check_bridge', { relay, target }),
  requestWake: (relay: string, target: string) => invoke<WakeReceipt>('connect_request_bridge_wake', { relay, target, confirmed: true }),
  checkNow: (fingerprint: string) => invoke<void>('connect_check_now', { fingerprint }),
  enable: (name: string, enabled: boolean) => invoke<ConnectStatus>('connect_set_enabled', { name, enabled }),
  acknowledgeIdentity: () => invoke<void>('connect_acknowledge_identity'),
  resetIdentity: (name: string) => invoke<ConnectStatus>('connect_reset_identity', { name, confirmed: true }),
  pair: (fingerprint: string | null, address: string | null) => invoke<void>('connect_pair', { fingerprint, address }),
  decide: (pairingId: string, code: string | null) => invoke<void>('connect_decide', { pairingId, code }),
  pairingCode: (pairingId: string) => invoke<string>('connect_pairing_code', { pairingId }),
  revoke: (fingerprint: string) => invoke<void>('connect_revoke', { fingerprint }),
  syncNow: (fingerprint: string) => invoke<void>('connect_sync_now', { fingerprint }),
  cancelSync: (fingerprint: string) => invoke<void>('connect_cancel_sync', { fingerprint }),
  sharing: (fingerprint: string) => invoke<[ShareGrant, ShareChoices]>('connect_sharing', { fingerprint }),
  saveSharing: (fingerprint: string, grant: ShareGrant) => invoke<void>('connect_save_sharing', { fingerprint, grant }),
  search: (query: { term: string; fingerprint: string | null; category: ShareCategory | null; offset: number }) =>
    invoke<SharedPage>('connect_search_shared', { query }),
  assistantUse: (fingerprint: string) => invoke<boolean>('connect_assistant_use', { fingerprint }),
  allowAssistant: (fingerprint: string, allowed: boolean) => invoke<void>('connect_allow_assistant', { fingerprint, allowed }),
  clearReceived: (fingerprint: string) => invoke<void>('connect_clear_received', { fingerprint, confirmed: true }),
  sendFiles: (fingerprint: string, folder: boolean) => invoke<Queued>('connect_send_files', { fingerprint, folder }),
  sendDropped: (ticket: string, fingerprint: string) => invoke<Queued>('connect_send_dropped', { ticket, fingerprint }),
  retryTransfer: (transferId: string) => invoke<Queued>('connect_retry_transfer', { transferId }),
  respondTransfer: (transferId: string, accept: boolean) => invoke<boolean>('connect_transfer_respond', { transferId, accept }),
  cancelTransfer: (transferId: string) => invoke<void>('connect_cancel_transfer', { transferId }),
  openReceived: (transferId: string) => invoke<void>('connect_open_received', { transferId }),
  requestFile: (fingerprint: string, entity: string, revision: number) =>
    invoke<boolean>('connect_request_file', { fingerprint, entity, revision }),
  approveFileRequest: (requestId: string, approve: boolean) =>
    invoke<boolean>('connect_approve_file_request', { requestId, approve }),
};

export const updateRequiredText = 'Atualize o SYNC neste computador para usar todas as funções. O pareamento e as permissões continuam valendo.';

export function connectError(cause: unknown) {
  return cause === 'connectDenied' ? 'A conexão foi recusada. Confira o endereço local ou o código de verificação.'
    : cause === 'connectPairInProgress' ? 'Já existe um pareamento em andamento.'
    : cause === 'connectPairExpired' ? 'A solicitação terminou. Inicie um novo pareamento.'
    : cause === 'connectAddressInUse' ? 'A porta local está ocupada.'
    : cause === 'connectPrivateAddress' ? 'Informe um endereço IPv4 privado ou da sua VPN, seguido da porta.'
    : cause === 'connectInternetAddress' ? 'Informe o endereço do seu servidor, no formato https://nome. Sem usuário, caminho ou parâmetros.'
    : cause === 'connectSharedServer' ? 'Esse é um servidor público, compartilhado com outras pessoas. O SYNC só usa um servidor seu.'
    : cause === 'connectOtherNetwork' ? 'O outro computador não foi alcançado pela rede local. Conecte os dois à mesma rede e tente de novo.'
    : cause === 'connectUpdateRequired' ? updateRequiredText
    : cause === 'connectBridgeDestination' ? 'Confira o MAC da placa de rede e o broadcast específico da rede de casa.'
    : cause === 'connectInvalidFile' ? 'Confira a pasta ou escolha arquivos deste computador. Atalhos não podem ser enviados.'
    : cause === 'connectTooLarge' ? 'O envio passa do limite de 20 mil itens, 1 TiB por arquivo ou 4 TiB no total. Divida em partes.'
    : cause === 'connectQueueFull' ? 'A fila de envios está cheia. Aguarde ou cancele um envio.'
    : cause === 'connectFileMissing' ? 'O arquivo ou a pasta foi movido ou removido.'
    : cause === 'connectIdentityLost' ? 'A chave deste computador no Connect não está disponível. Veja as opções em Dispositivos, em Este computador.'
    : cause === 'storageUnavailable' ? 'O armazenamento local do Connect está indisponível.'
    : 'O Connect não conseguiu concluir a operação.';
}
