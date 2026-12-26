import { invoke } from '../../platform/invoke.ts';
import { lazy, Suspense, useState, type ReactNode } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon, type IconName } from '../../components/layout/Icon';
import { deviceAvailability, pairedNames, routeLabel, rustdeskConfigured, rustdeskStatus, type RemoteDevice } from '../../core/connectivity';
import type { Capability, Device, Settings } from '../../core/devices';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native } from '../../platform/window';
import { AnywhereLocal, AnywherePeer } from '../connect/Anywhere';
import { InternetLocal } from '../connect/Internet';
import { bridgeAvailable, BridgeWake } from '../connect/BridgeWake';
import { connectApi, connectError, peerLabels, shareGapLabels, updateRequiredText, type Peer, type SyncDiagnostics } from '../connect/api';
import { ShareDialog } from '../connect/ShareDialog';
import { ConnectIdentity } from '../connect/ConnectIdentity';
import { TransferList } from '../connect/TransferList';
import { queuedText } from '../connect/transferText';
import { useConnect } from '../connect/useConnect';
import { RemoteLocalAccess, RemotePeerAccess } from '../remote/RemoteAccess';
import { useRemote } from '../remote/useRemote';
import { formatDateTime } from '../memory/time';
import { computerSetup, setups, SetupIcon, type Setup } from '../overview/LocalSetup';
import { ConnectivityDetails } from './ConnectivityDetails';
import { SettingsEditor } from './SettingsEditor';
import { RelinkDevice } from './RelinkDevice';
import { useRemoteComputers } from './useRemoteComputers';

const BridgePanel = lazy(async () => ({ default: (await import('../connect/BridgePanel')).BridgePanel }));

type Feedback = { text: string; error?: boolean } | null;

export function sinceLabel(at: number | null | undefined, now = Date.now()) {
  if (at == null) return 'Sem registro';
  const minutes = Math.round((now - at) / 60_000);
  if (minutes < 1) return 'Agora';
  if (minutes < 60) return `Há ${minutes} min`;
  if (minutes < 24 * 60) return `Há ${Math.round(minutes / 60)} h`;
  return formatDateTime(at);
}

export function Card({ icon, title, aside, children, className, id }: {
  icon: IconName; title: string; aside?: ReactNode; children: ReactNode; className?: string; id?: string;
}) {
  return <section className={'hub-card glass-surface' + (className ? ' ' + className : '')} aria-labelledby={id}>
    <header className="hub-card-header">
      <span className="hub-card-icon" aria-hidden="true"><Icon name={icon} /></span>
      <h3 id={id} tabIndex={id ? -1 : undefined}>{title}</h3>
      {aside}
    </header>
    {children}
  </section>;
}

export function ActionTile({ icon, label, onClick, disabled, tone, hint }: {
  icon: IconName; label: string; onClick: () => void; disabled?: boolean; tone?: 'primary' | 'danger'; hint?: string;
}) {
  return <button type="button" className="hub-action" data-tone={tone} disabled={disabled} onClick={onClick}
    title={hint} aria-description={disabled ? hint : undefined}>
    <span className="hub-action-icon" aria-hidden="true"><Icon name={icon} /></span>
    <span className="hub-action-label">{label}</span>
  </button>;
}

export function StatusPill({ state, children }: { state: string; children: ReactNode }) {
  return <span className="hub-status" data-state={state}>{children}</span>;
}

function Facts({ rows }: { rows: [string, ReactNode][] }) {
  return <dl className="hub-facts">{rows.map(([name, value]) => <div key={name}><dt>{name}</dt><dd>{value}</dd></div>)}</dl>;
}

/** Ligação entre este computador e o escolhido. Decorativa: o estado também aparece em texto no destaque. */
function LinkBeam({ state, localSetup }: { state: string; localSetup?: Setup }) {
  return <div className="hub-link" data-state={state} aria-hidden="true">
    <span className="hub-link-node"><SetupIcon setup={localSetup} /><small>Você</small></span>
    <span className="hub-link-beam"><span className="hub-link-flow" /></span>
  </div>;
}

function Message({ feedback }: { feedback: Feedback }) {
  return feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>;
}

const syncLabels: Record<SyncDiagnostics['state'], string> = {
  paused: 'Connect desativado', queued: 'Na fila', syncing: 'Sincronizando…', error: 'Requer atenção',
  synced: 'Sincronizado', waiting: 'Aguardando a primeira sincronização',
};

function SharedMemoryCard({ peer, busy, perform }: {
  peer: Peer; busy: boolean; perform: (operation: () => Promise<unknown>) => Promise<void>;
}) {
  const [sharing, setSharing] = useState(false);
  const sync = peer.sync;
  const attention = !!sync.shareGap || sync.state === 'error';
  const running = sync.state === 'queued' || sync.state === 'syncing';
  return <Card icon="memory" title="Memória compartilhada"
    aside={<StatusPill state={attention ? 'error' : running ? 'trying' : sync.state === 'synced' ? 'available' : 'unknown'}>
      {attention ? syncLabels.error : syncLabels[sync.state]}</StatusPill>}>
    <div className="hub-stats">
      <div><strong>{sync.receivedRecords.toLocaleString('pt-BR')}</strong><span>Registros recebidos</span></div>
      <div><strong>{sync.receivedFiles.toLocaleString('pt-BR')}</strong><span>Arquivos recebidos</span></div>
      <div><strong>{sync.sharedFiles.toLocaleString('pt-BR')}</strong><span>Arquivos que você compartilha</span></div>
    </div>
    {sync.shareGap && <p className="control-feedback" role="status">{shareGapLabels[sync.shareGap]}</p>}
    {sync.receiveError && <p className="control-feedback"><strong>Recebimento</strong> · {sync.receiveError}</p>}
    {sync.exportError && <p className="control-feedback"><strong>Exportação</strong> · {sync.exportError}</p>}
    {sync.sharedFiles >= sync.fileLimit && <small>Esta seleção publica até {sync.fileLimit.toLocaleString('pt-BR')} arquivos, dos mais recentes aos mais antigos.</small>}
    <footer className="hub-card-footer">
      <small>Última sincronização · {sinceLabel(sync.lastSuccessAtUtcMs)}</small>
      <div className="device-actions">
        <button type="button" className="ui-button" onClick={() => setSharing(true)}><Icon name="share" />Permissões</button>
        {running ? <button type="button" className="ui-button" disabled={busy}
          onClick={() => void perform(() => connectApi.cancelSync(peer.fingerprint))}>Cancelar</button>
          : <button type="button" className="ui-button" disabled={busy || sync.state === 'paused'}
            onClick={() => void perform(() => connectApi.syncNow(peer.fingerprint))}><Icon name="sync" />Sincronizar</button>}
      </div>
    </footer>
    {sharing && <ShareDialog key={peer.fingerprint} peer={peer} dismiss={() => setSharing(false)} />}
  </Card>;
}

export function RemoteDetail({ device, localSetup, candidates, wake, controlBusy, onWake, onEdit }: {
  device: RemoteDevice;
  candidates: readonly RemoteDevice[];
  localSetup?: Setup;
  wake?: { device: Device; action: Capability };
  controlBusy: boolean;
  onWake: () => void;
  onEdit: () => void;
}) {
  const { remote, attempts, connect, busy: remoteBusy } = useRemoteComputers();
  const { status, refresh } = useConnect();
  const { overview: access, choose } = useRemote();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [bridge, setBridge] = useState(false);
  const [unpair, setUnpair] = useState(false);
  const { peer, computer } = device;
  const attempt = attempts[device.id];
  const present = deviceAvailability(device, attempt);
  const online = peer?.state === 'online' && peer.operationsReady !== false;
  const canAccess = !!computer && !!remote?.clientInstalled && rustdeskConfigured(computer, remote.localId);
  // Sem resposta ainda, o próprio pedido diz se o outro lado sabe mostrar a tela.
  const canView = online && access?.peers.find(item => item.fingerprint === peer?.fingerprint)?.supported !== false;
  const canBridge = !!peer && peer.state !== 'online' && bridgeAvailable(status);
  const setup: Setup | undefined = setups.find(item => item.id === computer?.kind) ?? computerSetup(device.label);

  async function perform(operation: () => Promise<unknown>, onSuccess?: () => void) {
    setBusy(true);
    setFeedback(null);
    try { await operation(); onSuccess?.(); }
    catch (cause) { setFeedback({ text: connectError(cause), error: true }); }
    finally { refresh(); setBusy(false); }
  }

  return <div className="hub-detail-grid" key={device.id}>
    <section className="hub-hero glass-surface" aria-labelledby="hub-device-title">
      <div className="hub-hero-identity">
        <LinkBeam state={present.state} localSetup={localSetup} />
        <span className="hub-emblem" data-state={present.state}><SetupIcon setup={setup} /></span>
        <div className="hub-hero-copy">
          <h2 id="hub-device-title">{computer || !peer ? device.label
            : <SensitiveValue kind="name" label="Nome do dispositivo pareado" value={peer.name} />}</h2>
          <p><StatusPill state={present.state}>{present.label}</StatusPill>
            {peer && <small>Última comunicação · {sinceLabel(peer.lastSeenAtUtcMs)}</small>}</p>
        </div>
      </div>
      <div className="hub-actions" role="group" aria-label="Ações principais">
        <ActionTile icon="connect" tone="primary" label={attempt?.state === 'starting' ? 'Abrindo…' : 'Acessar'}
          disabled={!canAccess || remoteBusy} hint={canAccess ? 'Abrir acesso remoto pelo RustDesk' : rustdeskStatus(device, remote)}
          onClick={() => void connect(device.id)} />
        {peer && <ActionTile icon="eye" label="Ver a tela" disabled={!canView}
          hint={canView ? 'Ver e controlar pelo próprio SYNC' : online ? 'O SYNC do outro computador precisa ser atualizado'
            : 'Disponível quando este computador responder ao Connect'}
          onClick={() => choose({ fingerprint: peer.fingerprint, label: device.label })} />}
        {([false, true] as const).map(folder => <ActionTile key={String(folder)} icon={folder ? 'folder' : 'send'}
          label={folder ? 'Enviar pasta' : 'Enviar'} disabled={!online || busy}
          hint={online ? `Enviar ${folder ? 'pastas' : 'arquivos'} para este computador` : 'Disponível quando este computador responder ao Connect'}
          onClick={() => void perform(async () => {
            if (!peer) return;
            const text = queuedText(await connectApi.sendFiles(peer.fingerprint, folder));
            if (text) setFeedback({ text });
          })} />)}
        {(wake || canBridge) && <ActionTile icon="power" label={controlBusy ? 'Enviando…' : 'Despertar'}
          disabled={wake ? controlBusy || !wake.action.enabled : false}
          hint={wake ? wake.action.reason ?? 'Enviar Wake-on-LAN pela rede local' : 'Despertar por outro computador ligado em casa'}
          onClick={() => wake ? onWake() : setBridge(true)} />}
        <ActionTile icon="edit" label={computer ? 'Editar' : 'Cadastrar'}
          hint={computer ? 'Nome, tipo e ID RustDesk' : 'Dar um nome e vincular ao RustDesk'} onClick={onEdit} />
      </div>
      {attempt && <p role={attempt.state === 'failed' ? 'alert' : 'status'}
        className={'control-feedback' + (attempt.state === 'starting' ? ' motion-loading' : '')}>{attempt.message}</p>}
      {device.successor ? <RelinkDevice peer={device.successor} known={computer} candidates={[]} />
        : peer && !computer && <RelinkDevice peer={peer} candidates={candidates} />}
      {peer?.updateRequired && <p role="status" className="control-feedback">{updateRequiredText}</p>}
      <Message feedback={feedback} />
    </section>

    {peer ? <SharedMemoryCard peer={peer} busy={busy} perform={perform} />
      : <Card icon="memory" title="Memória compartilhada">
        <p className="hub-empty">Pareie este computador no SYNC Connect para pesquisar e trocar arquivos com ele.</p>
      </Card>}

    {peer && native && <Card icon="eye" title="Acesso à sua tela">
      <RemotePeerAccess fingerprint={peer.fingerprint} label={device.label} />
    </Card>}

    <Card icon="route" title="Conexão">
      <Facts rows={[
        ['Rota', peer ? routeLabel(peer.route) ?? peerLabels[peer.state] : 'Sem pareamento no Connect'],
        ['RustDesk', computer?.rustdeskId ? <SensitiveValue kind="rustdesk" label="ID RustDesk cadastrado" value={computer.rustdeskId} /> : 'Não cadastrado'],
        ...(peer && computer ? [['No Connect', <SensitiveValue kind="name" label="Nome anunciado no Connect" value={peer.name} />] as [string, ReactNode]] : []),
        ...(computer?.systemName ? [['Sistema', <SensitiveValue kind="name" label="Nome do sistema" value={computer.systemName} />] as [string, ReactNode]] : []),
      ]} />
      <div className="hub-disclosures">
        {peer && status?.active && <AnywherePeer peer={peer} status={status} busy={busy} perform={perform} refresh={refresh} />}
        <ConnectivityDetails device={device} remote={remote} attempt={attempt} wake={wake?.device} />
      </div>
      {peer && <footer className="hub-card-footer">
        <span />
        <button type="button" className="ui-button ui-button-danger" onClick={() => setUnpair(true)}>Remover pareamento</button>
      </footer>}
    </Card>

    {bridge && peer && <BridgeWake target={peer} dismiss={() => setBridge(false)} />}
    {unpair && peer && <Dialog title="Remover pareamento" onCancel={() => setUnpair(false)} busy={busy}>
      {close => <>
        <p>Remover <SensitiveValue kind="name" label="Dispositivo do pareamento" value={peer.name} /> encerra o acesso dele ao Connect local.</p>
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          <button className="ui-button ui-button-danger" type="button" disabled={busy} onClick={() =>
            void perform(() => connectApi.revoke(peer.fingerprint), () => close(() => setUnpair(false)))}>Remover</button>
        </div>
      </>}
    </Dialog>}
  </div>;
}

export function LocalDetail({ setup, localDevice, shutdown, wake, settings, controlBusy, controlRefreshing,
  onIdentify, onShutdown, onWake, onSaveSettings, onRefresh, onGuide }: {
  setup?: Setup;
  localDevice?: Device;
  shutdown?: Capability;
  wake?: { device: Device; action: Capability };
  settings: Settings;
  controlBusy: boolean;
  controlRefreshing: boolean;
  onIdentify: () => void;
  onShutdown: () => void;
  onWake: () => void;
  onSaveSettings: (settings: Settings) => Promise<boolean>;
  onRefresh: () => void;
  onGuide?: (topic: 'remote' | 'wol') => void;
}) {
  const { remote, loading, refresh: refreshRemote } = useRemoteComputers();
  const { status, refresh } = useConnect();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [name, setName] = useState<string | null>(null);
  const [manual, setManual] = useState('');
  const [editingWake, setEditingWake] = useState(false);
  const pairingBusy = busy || status?.pairingConnecting || !!status?.pairings.length;

  async function perform(operation: () => Promise<unknown>, onSuccess?: () => void) {
    setBusy(true);
    setFeedback(null);
    try { await operation(); onSuccess?.(); }
    catch (cause) {
      setFeedback({ text: typeof cause === 'string' && !cause.startsWith('connect') ? maskedText(cause) : connectError(cause), error: true });
    } finally { refresh(); setBusy(false); }
  }

  const localId = remote?.localId;
  const names = pairedNames(remote?.settings.computers ?? [], status?.peers ?? []);
  const chosenName = name ?? (status?.localName || setup?.label || '');
  return <div className="hub-detail-grid" key="local">
    <section className="hub-hero glass-surface" aria-labelledby="hub-device-title">
      <div className="hub-hero-identity">
        <span className="hub-emblem" data-state="available"><SetupIcon setup={setup} /></span>
        <div className="hub-hero-copy">
          <h2 id="hub-device-title">{setup?.label ?? 'Este computador'}</h2>
          <p><StatusPill state={status?.active ? 'available' : 'unknown'}>{status?.active ? 'Connect ativo' : 'Connect desativado'}</StatusPill>
            {native && localDevice?.detail && <small>{localDevice.detail}{localDevice.systemName && <> · <SensitiveValue kind="name"
              label="Nome do sistema" value={localDevice.systemName} /></>}</small>}</p>
        </div>
      </div>
      <div className="hub-actions" role="group" aria-label="Ações deste computador">
        {localId ? <ActionTile icon="copy" tone="primary" label="Copiar ID" hint="Copiar seu ID RustDesk para cadastrar em outro computador"
          onClick={() => void perform(async () => {
            await navigator.clipboard.writeText(localId);
            setFeedback({ text: 'ID copiado. Cole no SYNC do outro computador.' });
          })} />
          : <ActionTile icon="sync" label={loading ? 'Verificando…' : 'Verificar ID'} disabled={!native || loading}
            hint="Procurar o ID do RustDesk deste computador" onClick={() => void refreshRemote(true)} />}
        {remote?.clientInstalled ? <ActionTile icon="connect" label="RustDesk" hint="Abrir o RustDesk"
          onClick={() => void perform(() => invoke('open_remote_client'))} />
          : native && <ActionTile icon="updates" label="Instalar" hint="Instalar o RustDesk"
            onClick={() => void perform(() => invoke('open_rustdesk_guide'))} />}
        <ActionTile icon="edit" label="Identificar" hint="Escolher o tipo deste computador" onClick={onIdentify} />
        {shutdown && <ActionTile icon="power" tone="danger" label="Desligar" disabled={controlBusy || !shutdown.enabled}
          hint={shutdown.reason ?? 'Desligar este computador'} onClick={onShutdown} />}
      </div>
      {localId && <p className="hub-hero-note">Seu ID RustDesk <SensitiveValue kind="rustdesk" label="Seu ID RustDesk" value={localId} /></p>}
      <Message feedback={feedback} />
    </section>

    <Card icon="devices" title="SYNC Connect" id="hub-connect-title"
      aside={status?.active && <button type="button" className="ui-button hub-quiet" disabled={busy}
        onClick={() => void perform(() => connectApi.enable(status.localName, false))}>Desativar</button>}>
      {!status && <p className="motion-loading" role="status">Consultando o Connect…</p>}
      {status && <ConnectIdentity status={status} name={chosenName} refresh={refresh} />}
      {status && !status.active && status.identity !== 'lost' && <form className="device-settings" onSubmit={event => {
        event.preventDefault();
        void perform(() => connectApi.enable(chosenName.trim(), true));
      }}>
        <p className="hub-empty">Ative para parear computadores da mesma rede. O nome fica visível para eles.</p>
        <SensitiveInput kind="name" label="Nome deste computador" required maxLength={72}
          value={chosenName} onChange={setName} />
        <div className="device-actions"><button className="ui-button ui-button-primary"
          disabled={busy || !chosenName.trim()}>{busy ? 'Ativando…' : 'Ativar Connect'}</button></div>
      </form>}
      {status?.active && <>
        <Facts rows={[
          ['Nome na rede', <SensitiveValue kind="name" label="Nome no Connect" value={status.localName} />],
          ['Endereço', status.address ? <SensitiveValue kind="endpoint" label="Endereço e porta locais" value={status.address} /> : 'Indisponível'],
        ]} />
        {!status.discoveryAvailable && <small>A descoberta está indisponível. Você pode parear digitando um endereço local.</small>}
        {status.issue && <p className="control-feedback" role="status"><PrivateText value={status.issue} /></p>}
        <div className="hub-disclosures">
          <details>
            <summary>Parear por endereço</summary>
            <form className="device-settings" onSubmit={event => {
              event.preventDefault();
              if (!pairingBusy) void perform(() => connectApi.pair(null, manual.trim()));
            }}>
              <SensitiveInput kind="endpoint" label="Endereço e porta" required maxLength={25}
                placeholder="Endereço local e porta" value={manual} onChange={setManual} />
              <button type="submit" className="ui-button" disabled={pairingBusy || !manual.trim()}>Solicitar pareamento</button>
            </form>
          </details>
          <TransferList active={[]} history={status.transferHistory} busy={busy} perform={perform} />
        </div>
      </>}
    </Card>

    {native && !!status?.peers.length && <Card icon="eye" title="Acesso à sua tela">
      <RemoteLocalAccess nameOf={fingerprint => names.get(fingerprint) ?? 'Um computador removido'} />
    </Card>}

    {status?.active && <Card icon="route" title="Fora de casa">
      <p className="hub-empty">Converse com seus computadores longe de casa, pela internet ou pela sua VPN, e use um computador de casa para despertá-los.</p>
      <div className="hub-disclosures">
        <InternetLocal status={status} busy={busy} perform={perform} refresh={refresh} />
        <AnywhereLocal status={status} busy={busy} perform={perform} />
        <Suspense fallback={<p role="status" className="motion-loading">Carregando o Bridge…</p>}>
          <BridgePanel peers={status.peers} />
        </Suspense>
      </div>
    </Card>}

    <Card icon="power" title="Energia" aside={wake && <StatusPill state={wake.action.enabled ? 'available' : 'unknown'}>{wake.device.status}</StatusPill>}>
      {editingWake ? <SettingsEditor settings={settings} busy={controlBusy} save={onSaveSettings} close={() => setEditingWake(false)} />
        : <p className="hub-empty">{wake?.device.detail ?? 'Configure o Wake-on-LAN para ligar outro computador da rede local.'}</p>}
      {!editingWake && <footer className="hub-card-footer">
        <span />
        <div className="device-actions">
          {onGuide && <button type="button" className="ui-button hub-quiet" onClick={() => onGuide('wol')}>Tutorial</button>}
          <button type="button" className="ui-button" disabled={controlRefreshing} onClick={onRefresh}>
            {controlRefreshing ? 'Verificando…' : 'Atualizar'}</button>
          <button type="button" className="ui-button" onClick={() => setEditingWake(true)}>
            {settings.wakeTarget ? 'Configurar' : 'Configurar despertar'}</button>
          {wake && <button type="button" className="ui-button ui-button-primary" disabled={controlBusy || !wake.action.enabled}
            title={wake.action.reason ?? undefined} onClick={onWake}>Despertar</button>}
        </div>
      </footer>}
    </Card>
  </div>;
}
