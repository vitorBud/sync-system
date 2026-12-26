import { useEffect, useId, useRef, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Dialog, DialogDismiss, type CloseDialog } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import type { PanelView } from '../../components/layout/navigation';
import { deviceAvailability, projectDevices, rustdeskConfigured } from '../../core/connectivity';
import { native } from '../../platform/window';
import { type RemoteComputer } from '../controls/api';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { useControlCenter } from '../controls/useControlCenter';
import type { DeviceEntry } from '../controls/Controls';
import { RemoveComputerDialog } from '../controls/RemoveComputerDialog';
import { useLocalSetup, saveLocalSetup, setups, SetupIcon, SetupPicker, type Setup } from './LocalSetup';
import { peerLabels } from '../connect/api';
import { actionCount, pendingActions } from '../connect/pending';
import { useConnect } from '../connect/useConnect';
import { useRemote } from '../remote/useRemote';
import { Constellation, type MapDevice } from './DeviceMap';
import { deviceLinks } from './constellation';
import { moduleStates, useHomeFacts } from './useHomeFacts';
import { ContinueStrip } from '../workspace/ContinueStrip';
import type { WorkspaceEntry } from '../workspace/Workspace';
import './overview.css';

type ListedDevice = Pick<MapDevice, 'label' | 'setup' | 'peer' | 'successor' | 'attempt'> & { id: string | null };

function DeviceRow({ device, selected, detailsId, onSelect }: {
  device: ListedDevice | { id: null; label: string; setup?: Setup };
  selected: boolean;
  detailsId: string;
  onSelect: () => void;
}) {
  const local = device.id === null;
  const current = deviceAvailability({ ...device, id: device.id ?? 'local' }, 'attempt' in device ? device.attempt : undefined);
  return <button className="ecosystem-device glass-surface" type="button" data-local={local || undefined}
    data-state={local ? undefined : current.state} aria-pressed={selected} aria-controls={selected ? detailsId : undefined} onClick={onSelect}>
    <SetupIcon setup={device.setup} />
    <span className="ecosystem-device-copy">
      <strong>{device.label}</strong>
      <small>{local ? 'Este computador' : current.label}</small>
    </span>
  </button>;
}

export function Overview({ onOpenDevices, onNavigate, onOpenWorkspace }: {
  onOpenDevices: (entry?: DeviceEntry) => void;
  onNavigate: (view: PanelView) => void;
  onOpenWorkspace: (entry: WorkspaceEntry) => void;
}) {
  const setup = useLocalSetup();
  const { status: connect } = useConnect();
  const [editingSetup, setEditingSetup] = useState(false);
  const { remote, loading, error: loadError, busy, attempts, refresh, connect: openRustDesk, remove } = useRemoteComputers();
  const power = useControlCenter();
  const { overview: access } = useRemote();
  const home = useHomeFacts();
  const [mode, setMode] = useState<'map' | 'list'>('map');
  // null is the local computer. undefined leaves the map without a selection.
  const [selectedId, setSelectedId] = useState<string | null>();
  const [removingNow, setRemovingNow] = useState(false);
  const [removing, setRemoving] = useState<RemoteComputer | null>(null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);
  const detailsId = useId();
  const detailRef = useRef<HTMLElement>(null);

  const computers = remote?.settings.computers ?? [];
  const peers = connect?.peers ?? [];
  const devices = projectDevices(computers, peers);
  const diagram: MapDevice[] = devices.map(device => {
    const fingerprint = device.peer?.fingerprint;
    const same = (item: { fingerprint: string }) => item.fingerprint === fingerprint;
    return {
      ...device, setup: setups.find(setup => setup.id === device.computer?.kind), attempt: attempts[device.id],
      links: deviceLinks(device, {
        clipboard: home.clipboard?.enabled ? home.clipboard.peers.find(same) : undefined, remote: access?.peers.find(same),
        projects: home.workspace?.spaces.filter(space => space.links.some(link => link.peer === fingerprint && link.allowed)).length,
        storage: home.storagePeers?.find(same)?.allowed, rustdesk: rustdeskConfigured(device.computer, remote?.localId),
        wake: !!device.computer && power.settings?.wakeTarget?.deviceId === device.computer.deviceId,
      }),
    };
  });
  const online = peers.filter(peer => peer.state === 'online').length;
  const known = (value: number | undefined) => value === undefined ? '—' : value.toLocaleString('pt-BR');
  const facts = [
    { icon: 'devices', label: 'Cadastrados', value: known(remote && computers.length) },
    { icon: 'connect', label: 'Responderam', value: known(connect && online) },
    { icon: 'info', label: 'Aguardando você', value: known(connect && actionCount(pendingActions(connect))) },
    { icon: 'send', label: 'Transferências', value: known(connect?.transfers.length) },
  ] as const;
  const selectedDevice = diagram.find(device => device.id === selectedId);
  const selected = selectedDevice?.computer;
  const selectedPeer = selectedDevice?.peer;
  const lastAttempt = selectedDevice?.attempt;
  const local = { id: null, label: setup?.label || 'Este computador', setup };
  const showDetails = selectedId === null || selectedDevice !== undefined;
  const wakeLinked = selected !== undefined && power.settings?.wakeTarget?.deviceId === selected.deviceId;
  const wakeTarget = wakeLinked
    ? power.catalog?.devices.find(device => device.id === 'gamer_wake') : undefined;
  const wakeAction = wakeTarget?.capabilities.find(action => action.actionId === 'wake');
  const [wakeRequest, setWakeRequest] = useState<{ id: string; at: number; expires: number }>();
  const [wakeExpired, setWakeExpired] = useState(false);
  const wakeConfirmed = selectedPeer?.state === 'online' && wakeRequest !== undefined
    && (selectedPeer.lastSeenAtUtcMs ?? 0) >= wakeRequest.at;

  useEffect(() => {
    if (!wakeRequest) return;
    setWakeExpired(Date.now() >= wakeRequest.expires);
    const timer = window.setTimeout(() => setWakeExpired(true), Math.max(0, wakeRequest.expires - Date.now()));
    return () => window.clearTimeout(timer);
  }, [wakeRequest]);

  useEffect(() => {
    if (showDetails && mode === 'list') detailRef.current?.scrollIntoView({ block: 'nearest' });
  }, [mode, selectedId, showDetails]);

  function select(id: string | null) {
    setSelectedId(current => current === id ? undefined : id);
    setFeedback(null);
  }

  async function wakeSelected(id: string) {
    const at = Date.now();
    if (await power.controlCenter.execute({ deviceId: 'gamer_wake', actionId: 'wake', wakeTargetId: id })) {
      setWakeRequest({ id, at, expires: Date.now() + 75_000 });
    }
  }

  async function removeSelected(close: CloseDialog) {
    if (!remote || !removing || busy) return;
    setRemovingNow(true);
    try {
      await remove(removing.deviceId);
      close(() => setRemoving(null));
      setSelectedId(undefined);
      setFeedback({ text: 'Computador removido.' });
    } catch {
      setFeedback({ text: 'Não foi possível remover o computador cadastrado.', error: true });
    } finally {
      setRemovingNow(false);
    }
  }

  const details = showDetails && <section className="ecosystem-detail glass-surface glass-floating" id={detailsId}
    key={selectedId ?? 'local'} ref={detailRef}
    aria-labelledby={`${detailsId}-name`}>
    <div className="ecosystem-detail-device">
      <span className="ecosystem-detail-icon"><SetupIcon setup={selectedId === null ? setup : selectedDevice?.setup} /></span>
      <div className="ecosystem-detail-name">
        <h2 id={`${detailsId}-name`}>{selectedDevice?.label ?? local.label}</h2>
        {(selectedPeer?.name || (selectedId === null && connect?.localName)) && <SensitiveValue kind="name"
          label="Nome anunciado pelo Connect" value={selectedPeer?.name ?? connect?.localName ?? ''} />}
        {selectedPeer && <span>{peerLabels[selectedPeer.state]}</span>}
        {selected?.rustdeskId && <span>RustDesk <SensitiveValue kind="rustdesk" label="ID RustDesk cadastrado" value={selected.rustdeskId} /></span>}
        {selectedId === null && remote?.localId && <span>Seu ID RustDesk <SensitiveValue kind="rustdesk" label="Seu ID RustDesk" value={remote.localId} /></span>}
        {selectedId === null && !remote?.localId && setup && <span>Dispositivo atual</span>}
      </div>
    </div>
    <div className="ecosystem-actions">
      {selectedPeer && <button className="ui-button ecosystem-action" type="button" onClick={() => onOpenDevices({ type: 'connect' })}>
        <Icon name="connect" /> Gerenciar Connect
      </button>}
      {selected && <>
        {remote?.clientInstalled && rustdeskConfigured(selected, remote.localId)
          ? <button className="ui-button ui-button-primary ecosystem-action" type="button" disabled={busy}
              onClick={() => void openRustDesk(selected.deviceId)}><Icon name="connect" />
              {lastAttempt?.state === 'starting' ? 'Abrindo…' : 'Conectar pelo RustDesk'}</button>
          : <button className="ui-button ecosystem-action" type="button" onClick={() => onOpenDevices({ type: 'edit', id: selected.deviceId })}>
              <Icon name="connect" /> Configurar RustDesk
            </button>}
        {wakeLinked && <button className="ui-button ecosystem-action" type="button"
          disabled={!!power.busy || !wakeAction?.enabled} title={wakeAction?.reason ?? undefined}
          onClick={() => void wakeSelected(selected.deviceId)}>
          {power.busy === 'wake' ? 'Enviando…' : 'Enviar despertar'}
        </button>}
        <button className="ui-button ecosystem-action" type="button" disabled={busy}
          onClick={() => onOpenDevices({ type: 'edit', id: selected.deviceId })}><Icon name="edit" /> Editar</button>
        <button className="ui-button ui-button-danger ecosystem-action" type="button" disabled={busy}
          onClick={() => { setFeedback(null); setRemoving(selected); }}><Icon name="remove" /> Remover</button>
      </>}
      {selectedId === null && <button className="ui-button ecosystem-action" type="button" onClick={() => setEditingSetup(true)}>
        <Icon name="edit" />
        {setup ? 'Alterar dispositivo' : 'Identificar dispositivo'}
      </button>}
    </div>
    {!!selectedDevice?.links.length && <ul className="ecosystem-links" aria-label="Ligado entre este computador e o escolhido">
      {selectedDevice.links.map(link => <li key={link.id}><Icon name={link.icon} />{link.text}</li>)}
    </ul>}
    {lastAttempt && <p role={lastAttempt.state === 'failed' ? 'alert' : 'status'}
      className={'control-feedback' + (lastAttempt.state === 'starting' ? ' motion-loading' : '')}>{lastAttempt.message}</p>}
    {wakeLinked && !wakeAction?.enabled && <p className="control-feedback">
      {wakeTarget?.detail ?? 'Ainda não foi possível verificar a rota do despertar.'}
    </p>}
    {wakeLinked && power.error && <p className="control-feedback" role="alert">{maskedText(power.error)}</p>}
    {wakeRequest && wakeRequest.id === selectedId && <p className={'control-feedback' + (!wakeExpired && !wakeConfirmed ? ' motion-loading' : '')} role="status">
      {wakeConfirmed
        ? 'O Connect confirmou comunicação depois do envio.'
        : wakeExpired ? 'Pacote enviado. O SYNC ainda não confirmou comunicação.'
        : 'Inicialização solicitada. Aguardando disponibilidade.'}
    </p>}
  </section>;
  const message = feedback && !removing && <p role={feedback.error ? 'alert' : 'status'} className="control-feedback">
    {feedback.text}
  </p>;

  return <section className="ecosystem" aria-labelledby="ecosystem-title" data-mode={mode}>
    <header className="ecosystem-header">
      <div>
        <h1 id="ecosystem-title">Seus dispositivos</h1>
        <div className="ecosystem-count">
          {loading && <span role="status">Carregando cadastros…</span>}
          {remote && <span>{computers.length === 1 ? '1 computador cadastrado' : `${computers.length} computadores cadastrados`}</span>}
          {!!peers.length && <span>{online} com comunicação no Connect</span>}
          {!native && <span>Cadastros disponíveis no aplicativo desktop</span>}
        </div>
      </div>
      <div className="ecosystem-tools">
        <div className="ecosystem-switch segmented-control glass-surface" data-selected={mode}
          role="group" aria-label="Visualização dos dispositivos">
          <button type="button" aria-pressed={mode === 'map'} onClick={() => { if (mode !== 'map') hideSensitiveValues(); setMode('map'); }}>
            <Icon name="map" /> Mapa
          </button>
          <button type="button" aria-pressed={mode === 'list'} onClick={() => { if (mode !== 'list') hideSensitiveValues(); setMode('list'); }}>
            <Icon name="list" /> Lista
          </button>
        </div>
        {native && <button className="ui-button glass-surface ecosystem-add" type="button"
          onClick={() => onOpenDevices({ type: 'connect' })}><Icon name="connect" />
          {connect?.pairings.length ? 'Revisar pareamento' : 'SYNC Connect'}</button>}
        {native && <button className="ui-button glass-surface ecosystem-add" type="button"
          onClick={() => onOpenDevices({ type: 'add' })}><Icon name="add" /> Adicionar</button>}
      </div>
    </header>

    {loadError && <div className="ecosystem-load-error">
      <p className="control-feedback" role="alert">{loadError}</p>
      <button className="ui-button" type="button" disabled={loading} onClick={() => void refresh()}>Tentar novamente</button>
    </div>}

    <ContinueStrip offers={home.workspace?.offers} peers={peers} computers={computers} onOpen={id => onOpenWorkspace({ type: 'open', id })} />

    {mode === 'map' ? <>
      <Constellation local={local} computers={diagram} modules={moduleStates(home)} selected={selectedId} detailsId={detailsId}
        facts={[...facts]} onSelect={select} onNavigate={onNavigate} onShowList={() => setMode('list')}
        onAdd={native && remote ? () => onOpenDevices({ type: 'connect' }) : undefined} />
      {details}
      {message}
    </> : <ul className="ecosystem-list">
      {[local, ...diagram].map(device => <li key={device.id ?? 'local'}>
        <DeviceRow device={device} selected={device.id === selectedId} detailsId={detailsId} onSelect={() => select(device.id)} />
        {device.id === selectedId && <>{details}{message}</>}
      </li>)}
    </ul>}
    {mode === 'list' && !showDetails && message}

    {editingSetup && <Dialog title="Identificar este computador" onCancel={() => setEditingSetup(false)}>
      {close => <><SetupPicker current={setup} onSelect={choice => {
        saveLocalSetup(choice);
        close();
      }} />
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
      </div></>}
    </Dialog>}
    {removing && <RemoveComputerDialog computer={removing} busy={removingNow}
      error={feedback?.error ? feedback.text : undefined} onConfirm={close => void removeSelected(close)}
      onCancel={() => { setRemoving(null); setFeedback(null); }} />}
  </section>;
}
