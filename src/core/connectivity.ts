import type { RemoteComputer, RemoteState } from '../features/controls/api.ts';
import type { Peer } from '../features/connect/api.ts';
import { maskedText } from '../design-system/privacy/textPatterns.ts';

export type RemoteDevice = { id: string; label: string; computer?: RemoteComputer; peer?: Peer;
  /** Novo pareamento do mesmo computador, com outra chave, à espera de confirmação. */
  successor?: Peer };
export type ConnectionAttempt = { state: 'starting' | 'handedOff' | 'failed'; message: string };

export function isDeviceLabel(name: string) {
  const value = name.trim();
  return /\p{L}/u.test(value) && !/\b\d{6,16}\b|\b(?:\d{3}[- ]?){2}\d{3,4}\b|\b[\da-f]{12}\b|^rustdesk(?:\s+\d+)?$/i.test(value)
    && maskedText(value) === value;
}

export function deviceLabel(name: string) {
  return isDeviceLabel(name) ? name.trim() : 'Computador cadastrado';
}

export function rustdeskConfigured(computer: RemoteComputer | undefined, localId?: string | null) {
  return !!computer?.rustdeskId && /^[1-9]\d{0,15}$/.test(computer.rustdeskId) && computer.rustdeskId !== localId;
}

export function projectDevices(computers: readonly RemoteComputer[], peers: readonly Peer[]): RemoteDevice[] {
  const byKey = new Map(peers.map(peer => [peer.fingerprint, peer]));
  const linked = new Set<string>();
  const devices: RemoteDevice[] = computers.map(computer => {
    const fingerprint = computer.connectFingerprint;
    if (fingerprint) linked.add(fingerprint);
    const peer = fingerprint ? byKey.get(fingerprint) : undefined;
    // Não vira um segundo cartão, mas também não herda nada antes da confirmação.
    const successor = fingerprint && !peer ? peers.find(item => item.previousFingerprint === fingerprint
      && !computers.some(other => other.connectFingerprint === item.fingerprint)) : undefined;
    if (successor) linked.add(successor.fingerprint);
    return { id: computer.deviceId, label: deviceLabel(computer.name), computer, peer, ...(successor && { successor }) };
  });
  const unmatched = peers.filter(peer => !linked.has(peer.fingerprint))
    .sort((a, b) => a.deviceId.localeCompare(b.deviceId));
  devices.push(...unmatched.map(peer => ({ id: 'peer:' + peer.deviceId, label: 'Dispositivo pareado', peer })));
  return devices;
}

/** Nome de exibição de cada pareamento, pela chave. Dois sem nome revisado ainda precisam ser distinguíveis. */
export function pairedNames(computers: readonly RemoteComputer[], peers: readonly Peer[]) {
  const paired = projectDevices(computers, peers).flatMap(({ label, peer }) => peer ? [{ label, key: peer.fingerprint }] : []);
  return new Map(paired.map(({ label, key }) => [key, paired.filter(item => item.label === label).length > 1
    ? `${label} (Connect ${peers.findIndex(peer => peer.fingerprint === key) + 1})` : label]));
}

export function availability(peer: Peer | undefined, attempt?: ConnectionAttempt) {
  if (attempt?.state === 'starting') return { state: 'trying', label: 'Abrindo RustDesk…' } as const;
  if (peer?.state === 'online') return { state: 'available', label: routeLabel(peer.route) ?? 'Connect respondeu' } as const;
  if (peer?.state === 'connecting' || peer?.state === 'reconnecting') return { state: 'trying', label: 'Consultando Connect…' } as const;
  if (peer?.state === 'identityChanged' || peer?.state === 'trustRevoked') return { state: 'unavailable', label: 'Verifique o pareamento' } as const;
  if (peer?.lastSeenAtUtcMs != null) return { state: 'unknown', label: 'Sem comunicação recente' } as const;
  return { state: 'unknown', label: 'Disponibilidade desconhecida' } as const;
}

/** Estado de um cartão, incluindo o pareamento novo que ainda precisa ser confirmado. */
export function deviceAvailability(device: RemoteDevice, attempt?: ConnectionAttempt) {
  return device.successor && attempt?.state !== 'starting'
    ? { state: 'unavailable', label: 'Confirme o novo pareamento' } as const
    : availability(device.peer, attempt);
}

/** Cadastros que podem ser o mesmo computador de um pareamento sem cadastro. */
export function relinkCandidates(devices: readonly RemoteDevice[]) {
  return devices.filter(device => device.computer && !device.successor && device.peer?.state !== 'online');
}

const routeLabels = {
  local: 'Conexão local', private: 'Rede privada', direct: 'Direta pela internet',
  relay: 'Pelo seu servidor', internet: 'Pela internet',
} as const;

export function routeLabel(route: Peer['route']) {
  return route ? routeLabels[route] : undefined;
}

export function rustdeskStatus(device: RemoteDevice, remote: RemoteState | undefined) {
  if (device.computer?.rustdeskId && device.computer.rustdeskId === remote?.localId) return 'Este cadastro usa o ID desta máquina.';
  if (!rustdeskConfigured(device.computer)) return 'Cadastre o ID exibido no RustDesk do outro computador.';
  if (!remote) return 'Aguardando verificação do cliente RustDesk.';
  if (!remote.clientInstalled) return 'Instale o RustDesk neste computador para solicitar acesso.';
  return 'Pode solicitar acesso pelo RustDesk. O cliente confirma a sessão e a autenticação.';
}
