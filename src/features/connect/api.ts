import { invoke } from '@tauri-apps/api/core';

export const peerLabels = {
  paired: 'Pareado', connecting: 'Conectando…', online: 'SYNC online',
  offline: 'SYNC offline', reconnecting: 'Reconectando…', identityChanged: 'Verifique a identidade',
  trustRevoked: 'Pareamento revogado na origem',
} as const;

export type Peer = {
  fingerprint: string; installation: string; name: string; lastSeenAtUtcMs: number | null;
  state: keyof typeof peerLabels;
  syncing: boolean;
};
export type Nearby = { fingerprint: string; name: string; address: string; compatible: boolean };
export type Pairing = { id: string; name: string; incoming: boolean; code: string; expiresAtUtcMs: number; confirmed: boolean };
export const transferLabels = {
  awaitingDestination: 'Aguardando seu aceite', waitingForAcceptance: 'Aguardando aceite no destino',
  streaming: 'Transferindo', complete: 'Concluído', cancelled: 'Cancelado', declined: 'Recusado',
  insufficientSpace: 'Espaço insuficiente', invalidFile: 'Arquivo ou destino inválido',
  expired: 'Oferta expirada', interrupted: 'Transferência interrompida',
} as const;
export type Transfer = {
  id: string; peerName: string; name: string; incoming: boolean; bytes: number; size: number;
  state: keyof typeof transferLabels; bytesPerSecond: number; atUtcMs: number; saved: boolean;
};
export type FileRequest = { id: string; title: string; peerName: string };
export type ConnectStatus = {
  enabled: boolean; active: boolean; localName: string; address: string | null;
  discoveryAvailable: boolean; nearby: Nearby[]; peers: Peer[]; pairings: Pairing[]; issue: string | null; sharedRevision: number;
  pairingConnecting: boolean;
  transfers: Transfer[]; transferHistory: Transfer[];
  fileRequests: FileRequest[];
};

export const shareLabels = {
  files: 'Metadados de arquivos', projects: 'Projetos', applications: 'Aplicativos instalados',
  device: 'Hardware', games: 'Biblioteca de jogos', activities: 'Sessões de uso resumidas',
  git: 'Git · branch e hash', continuity: 'Continuidade digital',
} as const;
export type ShareCategory = keyof typeof shareLabels;
export type ShareScope = { id: string; authorizedAtUtcMs: number };
export type ShareGrant = { categories: ShareCategory[]; folders: ShareScope[]; projects: ShareScope[] };
export type ShareChoice = { scope: ShareScope; label: string };
export type ShareChoices = { folders: ShareChoice[]; projects: ShareChoice[] };
export type SharedHit = {
  fingerprint: string; installation: string; name: string; syncedAtUtcMs: number;
  item: { id: string; category: ShareCategory; title: string; detail: string | null; observedAtUtcMs: number; revision: number };
};
export type SharedPage = { hits: SharedHit[]; nextOffset: number | null };

export const connectApi = {
  status: () => invoke<ConnectStatus>('connect_status'),
  enable: (name: string, enabled: boolean) => invoke<ConnectStatus>('connect_set_enabled', { name, enabled }),
  pair: (fingerprint: string | null, address: string | null) => invoke<void>('connect_pair', { fingerprint, address }),
  decide: (pairingId: string, code: string | null) => invoke<void>('connect_decide', { pairingId, code }),
  revoke: (fingerprint: string) => invoke<void>('connect_revoke', { fingerprint }),
  sharing: (fingerprint: string) => invoke<[ShareGrant, ShareChoices]>('connect_sharing', { fingerprint }),
  saveSharing: (fingerprint: string, grant: ShareGrant) => invoke<void>('connect_save_sharing', { fingerprint, grant }),
  search: (query: { term: string; fingerprint: string | null; category: ShareCategory | null; offset: number }) =>
    invoke<SharedPage>('connect_search_shared', { query }),
  clearReceived: (fingerprint: string) => invoke<void>('connect_clear_received', { fingerprint, confirmed: true }),
  sendFiles: (fingerprint: string) => invoke<number>('connect_send_files', { fingerprint }),
  respondTransfer: (transferId: string, accept: boolean) => invoke<boolean>('connect_transfer_respond', { transferId, accept }),
  cancelTransfer: (transferId: string) => invoke<void>('connect_cancel_transfer', { transferId }),
  openReceived: (transferId: string) => invoke<void>('connect_open_received', { transferId }),
  requestFile: (fingerprint: string, entity: string, revision: number) =>
    invoke<boolean>('connect_request_file', { fingerprint, entity, revision }),
  approveFileRequest: (requestId: string, approve: boolean) =>
    invoke<boolean>('connect_approve_file_request', { requestId, approve }),
};

export function connectError(cause: unknown) {
  return cause === 'connectDenied' ? 'A conexão foi recusada. Confira o endereço local ou o código de verificação.'
    : cause === 'connectPairInProgress' ? 'Já existe um pareamento em andamento.'
    : cause === 'connectPairExpired' ? 'A solicitação terminou. Inicie um novo pareamento.'
    : cause === 'connectAddressInUse' ? 'A porta local está ocupada.'
    : cause === 'connectInvalidFile' ? 'Confira a pasta ou selecione até quatro arquivos locais de até 512 MiB cada.'
    : cause === 'connectFileMissing' ? 'O arquivo ou a pasta foi movido ou removido.'
    : cause === 'storageUnavailable' ? 'O armazenamento local do Connect está indisponível.'
    : 'O Connect não conseguiu concluir a operação.';
}
