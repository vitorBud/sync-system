import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Dialog, DialogDismiss, type CloseDialog } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { availability, projectDevices, rustdeskConfigured, type ConnectionAttempt } from '../../core/connectivity';
import { SyncOrb } from '../../components/SyncOrb/SyncOrb';
import { native } from '../../platform/window';
import { type RemoteComputer } from '../controls/api';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { useControlCenter } from '../controls/useControlCenter';
import type { DeviceEntry } from '../controls/Controls';
import { RemoveComputerDialog } from '../controls/RemoveComputerDialog';
import { readLocalSetup, saveLocalSetup, setups, SetupIcon, SetupPicker, type Setup } from './LocalSetup';
import { peerLabels, type Peer } from '../connect/api';
import { useConnect } from '../connect/useConnect';
import './overview.css';

const localPosition = { x: 17, y: 47 };
const remotePositions = [{ x: 81, y: 22 }, { x: 85, y: 69 }, { x: 20, y: 16 }, { x: 20, y: 78 }];

type DiagramDevice = {
  id: string | null;
  setup?: Setup;
  peer?: Peer;
  label: string;
  attempt?: ConnectionAttempt;
};

function DeviceButton({ device, selected, detailsId, onSelect, position }: {
  device: DiagramDevice;
  selected: boolean;
  detailsId: string;
  onSelect: () => void;
  position?: { x: number; y: number };
}) {
  const local = device.id === null;
  const current = availability(device.peer, device.attempt);
  const style = position ? { '--device-x': `${position.x}%`, '--device-y': `${position.y}%` } as CSSProperties : undefined;

  return <button className="ecosystem-device glass-surface" type="button" style={style} data-local={local || undefined}
    data-availability={local ? undefined : current.state}
    data-anchor={position ? (position.x < 50 ? 'right' : 'left') : undefined}
    aria-pressed={selected} aria-controls={selected ? detailsId : undefined} onClick={onSelect}>
    <SetupIcon setup={device.setup} />
    <span className="ecosystem-device-copy">
      <strong>{device.label}</strong>
      <small>{local ? 'Este computador' : current.label}</small>
    </span>
  </button>;
}

function Diagram({ local, computers, selected, detailsId, onSelect }: {
  local: DiagramDevice;
  computers: DiagramDevice[];
  selected: string | null | undefined;
  detailsId: string;
  onSelect: (id: string | null) => void;
}) {
  const orbit = computers.slice(0, remotePositions.length);

  const nodes = [
    { device: local, position: localPosition },
    ...orbit.map((device, index) => ({ device, position: remotePositions[index] })),
  ];

  return <div className="ecosystem-diagram" role="group" aria-label="Mapa dos dispositivos cadastrados">
    <div className="ecosystem-orb"><SyncOrb /></div>
    {nodes.map(({ device, position: { x, y } }) => {
      const left = x < 50;
      const originX = 50 + (x - 50) * 0.49;
      const originY = 47 + (y - 47) * 0.64 + (device.id === null ? 9 : 0);
      const startY = left ? y : originY;
      const endY = left ? originY : y;
      const style = {
        left: left ? `calc(${x}% + var(--node-width) / 2)` : `${originX}%`,
        width: `calc(${Math.abs(originX - x)}% - var(--node-width) / 2)`,
      };
      return <svg key={device.id ?? 'local'} className="ecosystem-link" data-local={device.id === null || undefined}
        data-connect-state={device.peer?.state}
        data-syncing={device.peer?.syncing || undefined}
        data-selected={device.id === selected || undefined} style={style} viewBox="0 0 100 100"
        preserveAspectRatio="none" aria-hidden="true" focusable="false">
        <path vectorEffect="non-scaling-stroke" d={`M 0 ${startY} C 52 ${startY}, 48 ${endY}, 100 ${endY}`} />
        <path className="ecosystem-link-knot" vectorEffect="non-scaling-stroke" d={`M ${left ? 100 : 0} ${originY} h .025`} />
      </svg>;
    })}
    {nodes.map(({ device, position }) => (
      <DeviceButton key={device.id ?? 'local'} device={device} position={position}
        selected={device.id === selected} detailsId={detailsId} onSelect={() => onSelect(device.id)} />
    ))}
  </div>;
}

export function Overview({ onOpenDevices }: {
  onOpenDevices: (entry?: DeviceEntry) => void;
}) {
  const [setup, setSetup] = useState(readLocalSetup);
  const { status: connect } = useConnect();
  const [editingSetup, setEditingSetup] = useState(false);
  const { remote, loading, error: loadError, busy, attempts, refresh, connect: openRustDesk, remove } = useRemoteComputers();
  const power = useControlCenter();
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
  const diagram = devices.map(device => ({
    ...device, setup: setups.find(setup => setup.id === device.computer?.kind), attempt: attempts[device.id],
  }));
  const selectedDevice = diagram.find(device => device.id === selectedId);
  const selected = selectedDevice?.computer;
  const selectedPeer = selectedDevice?.peer;
  const lastAttempt = selectedDevice?.attempt;
  const local = { id: null, label: setup?.label || 'Este computador', setup };
  const hasOverflow = diagram.length > remotePositions.length;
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
    if (showDetails) detailRef.current?.scrollIntoView({ block: 'nearest' });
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

  return <section className="ecosystem" aria-labelledby="ecosystem-title"
    data-map-context={mode === 'map' && showDetails || undefined} data-map-overflow={mode === 'map' && hasOverflow || undefined}>
    <header className="ecosystem-header">
      <div>
        <h1 id="ecosystem-title">Seus dispositivos</h1>
        <div className="ecosystem-count">
          {loading && <span role="status">Carregando cadastros…</span>}
          {remote && <span>{computers.length === 1 ? '1 computador cadastrado' : `${computers.length} computadores cadastrados`}</span>}
          {!!peers.length && <span>{peers.filter(peer => peer.state === 'online').length} com comunicação no Connect</span>}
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

    {mode === 'map' ? <>
      <Diagram local={local} computers={diagram} selected={selectedId} detailsId={detailsId} onSelect={select} />
      {hasOverflow && <button className="text-link ecosystem-overflow" type="button" onClick={() => setMode('list')}>
        Ver todos os {diagram.length} computadores
      </button>}
      {details}
      {message}
    </> : <ul className="ecosystem-list">
      {[local, ...diagram].map(device => <li key={device.id ?? 'local'}>
        <DeviceButton device={device} selected={device.id === selectedId} detailsId={detailsId} onSelect={() => select(device.id)} />
        {device.id === selectedId && <>{details}{message}</>}
      </li>)}
    </ul>}
    {mode === 'list' && !showDetails && message}

    {editingSetup && <Dialog title="Identificar este computador" onCancel={() => setEditingSetup(false)}>
      {close => <><SetupPicker current={setup} onSelect={choice => {
        saveLocalSetup(choice);
        setSetup(choice);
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
