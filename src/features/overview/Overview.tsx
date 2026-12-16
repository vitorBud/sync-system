import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { Dialog, DialogDismiss, type CloseDialog } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { SyncOrb } from '../../components/SyncOrb/SyncOrb';
import { native } from '../../platform/window';
import { connectRemoteComputer, readRemoteComputers, removeRemoteComputer,
  type RemoteComputer, type RemoteState } from '../controls/api';
import type { DeviceEntry } from '../controls/Controls';
import { RemoveComputerDialog } from '../controls/RemoveComputerDialog';
import { computerSetup, readLocalSetup, saveLocalSetup, SetupIcon, SetupPicker, type Setup } from './LocalSetup';
import { peerLabels, type Peer } from '../connect/api';
import { useConnect } from '../connect/useConnect';
import './overview.css';

const localPosition = { x: 17, y: 47 };
const remotePositions = [{ x: 81, y: 22 }, { x: 85, y: 69 }, { x: 20, y: 16 }, { x: 20, y: 78 }];

type DiagramDevice = {
  id: string | null;
  name: string;
  setup?: Setup;
  peer?: Peer;
  alias: string;
};

function DeviceButton({ device, selected, detailsId, onSelect, position }: {
  device: DiagramDevice;
  selected: boolean;
  detailsId: string;
  onSelect: () => void;
  position?: { x: number; y: number };
}) {
  const local = device.id === null;
  const style = position ? { '--device-x': `${position.x}%`, '--device-y': `${position.y}%` } as CSSProperties : undefined;

  return <button className="ecosystem-device glass-surface" type="button" style={style} data-local={local || undefined}
    data-anchor={position ? (position.x < 50 ? 'right' : 'left') : undefined}
    aria-pressed={selected} aria-controls={selected ? detailsId : undefined} onClick={onSelect}>
    <SetupIcon setup={local ? device.setup : computerSetup(device.name)} />
    <span className="ecosystem-device-copy">
      <strong>{device.alias}</strong>
      <small>{local ? 'Este computador' : device.peer ? peerLabels[device.peer.state] : 'RustDesk · Cadastrado'}</small>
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
  const active = computers.find(computer => computer.id === selected);
  if (active && !orbit.some(computer => computer.id === active.id)) orbit[orbit.length - 1] = active;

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
  const [remote, setRemote] = useState<RemoteState | null>(null);
  const [loading, setLoading] = useState(native);
  const [loadError, setLoadError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const [mode, setMode] = useState<'map' | 'list'>('map');
  // null is the local computer. undefined leaves the map without a selection.
  const [selectedId, setSelectedId] = useState<string | null>();
  const [busy, setBusy] = useState<'connect' | 'remove' | null>(null);
  const [removing, setRemoving] = useState<RemoteComputer | null>(null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);
  const detailsId = useId();
  const detailRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!native) return;
    let mounted = true;
    readRemoteComputers()
      .then(value => { if (mounted) setRemote(value); })
      .catch(error => { if (mounted) setLoadError(String(error)); })
      .finally(() => { if (mounted) setLoading(false); });
    return () => { mounted = false; };
  }, [attempt]);

  const computers = remote?.settings.computers.filter(computer => computer.id !== remote.localId) ?? [];
  const paired: DiagramDevice[] = (connect?.peers ?? []).map((peer, index) => ({
    id: 'connect:' + peer.fingerprint, name: peer.name, peer, alias: `Connect ${index + 1}`,
  }));
  const diagram = [...paired, ...computers.map((computer, index) => ({ ...computer, alias: `RustDesk ${index + 1}` }))];
  const selected = computers.find(computer => computer.id === selectedId);
  const selectedPeer = paired.find(computer => computer.id === selectedId)?.peer;
  const local = { id: null, name: connect?.localName || '', alias: setup?.label || 'Este computador', setup };
  const hasOverflow = diagram.length > remotePositions.length;
  const showDetails = selectedId === null || selected !== undefined || selectedPeer !== undefined;

  useEffect(() => {
    if (showDetails) detailRef.current?.scrollIntoView({ block: 'nearest' });
  }, [mode, selectedId, showDetails]);

  function select(id: string | null) {
    setSelectedId(current => current === id ? undefined : id);
    setFeedback(null);
  }

  async function operate(action: 'connect' | 'remove', task: () => Promise<string>) {
    setBusy(action);
    setFeedback(null);
    try {
      setFeedback({ text: await task() });
    } catch (error) {
      setFeedback({ text: String(error), error: true });
    } finally {
      setBusy(null);
    }
  }

  function removeSelected(close: CloseDialog) {
    if (!remote || !removing || busy) return;
    void operate('remove', async () => {
      const settings = await removeRemoteComputer(remote.settings.computers, removing.id);
      setRemote({ ...remote, settings });
      close(() => setRemoving(null));
      setSelectedId(undefined);
      return 'Computador removido.';
    });
  }

  const details = showDetails && <section className="ecosystem-detail glass-surface glass-floating" id={detailsId}
    key={selectedId ?? 'local'} ref={detailRef}
    aria-labelledby={`${detailsId}-name`}>
    <div className="ecosystem-detail-device">
      <span className="ecosystem-detail-icon"><SetupIcon setup={selectedPeer || selected ? computerSetup((selectedPeer ?? selected)!.name) : setup} /></span>
      <div className="ecosystem-detail-name">
        <h2 id={`${detailsId}-name`}>{diagram.find(device => device.id === selectedId)?.alias ?? local.alias}</h2>
        {(selectedPeer?.name || selected?.name || local.name) && <SensitiveValue kind="name" label="Nome do dispositivo"
          value={selectedPeer?.name ?? selected?.name ?? local.name} />}
        {selectedPeer && <span>{peerLabels[selectedPeer.state]}</span>}
        {selected && <span>RustDesk <SensitiveValue kind="rustdesk" label="ID RustDesk cadastrado" value={selected.id} /></span>}
        {selectedId === null && remote?.localId && <span>Seu ID RustDesk <SensitiveValue kind="rustdesk" label="Seu ID RustDesk" value={remote.localId} /></span>}
        {selectedId === null && !remote?.localId && setup && <span>Dispositivo atual</span>}
      </div>
    </div>
    <div className="ecosystem-actions">
      {selectedPeer ? <button className="ui-button ecosystem-action" type="button" onClick={() => onOpenDevices({ type: 'connect' })}>
        <Icon name="connect" /> Gerenciar Connect
      </button> : selected ? <>
        {remote?.clientInstalled
          ? <button className="ui-button ui-button-primary ecosystem-action" type="button" disabled={busy !== null}
              onClick={() => void operate('connect', async () => {
                await connectRemoteComputer(selected.id);
                return 'Continue a conexão na janela do RustDesk.';
              })}><Icon name="connect" />{busy === 'connect' ? 'Abrindo…' : 'Conectar pelo RustDesk'}</button>
          : <button className="ui-button ecosystem-action" type="button" onClick={() => onOpenDevices()}>
              <Icon name="connect" /> Configurar RustDesk
            </button>}
        <button className="ui-button ecosystem-action" type="button" disabled={busy !== null}
          onClick={() => onOpenDevices({ type: 'edit', id: selected.id })}><Icon name="edit" /> Editar</button>
        <button className="ui-button ui-button-danger ecosystem-action" type="button" disabled={busy !== null}
          onClick={() => { setFeedback(null); setRemoving(selected); }}><Icon name="remove" /> Remover</button>
      </> : <button className="ui-button ecosystem-action" type="button" onClick={() => setEditingSetup(true)}>
        <Icon name="edit" />
        {setup ? 'Alterar dispositivo' : 'Identificar dispositivo'}
      </button>}
    </div>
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
          {!!paired.length && <span>{paired.filter(item => item.peer?.state === 'online').length} online no Connect</span>}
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
      <button className="ui-button" type="button" onClick={() => {
        setLoadError('');
        setLoading(true);
        setAttempt(value => value + 1);
      }}>Tentar novamente</button>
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
    {removing && <RemoveComputerDialog computer={removing} busy={busy === 'remove'}
      error={feedback?.error ? feedback.text : undefined} onConfirm={removeSelected}
      onCancel={() => { setRemoving(null); setFeedback(null); }} />}
  </section>;
}
