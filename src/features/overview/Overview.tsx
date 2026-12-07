import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';
import { Dialog } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { SyncOrb } from '../../components/SyncOrb/SyncOrb';
import type { OrbMotion } from '../../components/SyncOrb/motion';
import { native } from '../../platform/window';
import { connectRemoteComputer, readRemoteComputers, removeRemoteComputer,
  type RemoteComputer, type RemoteState } from '../controls/api';
import type { DeviceEntry } from '../controls/Controls';
import { RemoveComputerDialog } from '../controls/RemoveComputerDialog';
import { computerSetup, readLocalSetup, saveLocalSetup, SetupIcon, SetupPicker, type Setup } from './LocalSetup';
import './overview.css';

const localPosition = { x: 17, y: 47 };
const remotePositions = [{ x: 81, y: 22 }, { x: 85, y: 69 }, { x: 20, y: 16 }, { x: 20, y: 78 }];

type DiagramDevice = {
  id: string | null;
  name: string;
  setup?: Setup;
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
    aria-pressed={selected} aria-controls={selected ? detailsId : undefined} title={device.name} onClick={onSelect}>
    <SetupIcon setup={local ? device.setup : computerSetup(device.name)} />
    <span className="ecosystem-device-copy">
      <strong>{device.name}</strong>
      <small>{local ? (device.setup ? 'Este computador' : 'Tipo não definido') : 'Cadastrado'}</small>
    </span>
  </button>;
}

function Diagram({ local, computers, selected, detailsId, motion, onSelect }: {
  local: DiagramDevice;
  computers: RemoteComputer[];
  selected: string | null | undefined;
  detailsId: string;
  motion: OrbMotion;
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
    <div className="ecosystem-orb"><SyncOrb motion={motion} /></div>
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

export function Overview({ motion, onOpenDevices }: {
  motion: OrbMotion;
  onOpenDevices: (entry?: DeviceEntry) => void;
}) {
  const [setup, setSetup] = useState(readLocalSetup);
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
  const selected = computers.find(computer => computer.id === selectedId);
  const local = { id: null, name: setup?.label ?? 'Este computador', setup };
  const hasOverflow = computers.length > remotePositions.length;
  const showDetails = selectedId === null || selected !== undefined;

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

  function removeSelected() {
    if (!remote || !removing || busy) return;
    void operate('remove', async () => {
      const settings = await removeRemoteComputer(remote.settings.computers, removing.id);
      setRemote({ ...remote, settings });
      setRemoving(null);
      setSelectedId(undefined);
      return 'Computador removido.';
    });
  }

  const details = showDetails && <section className="ecosystem-detail glass-surface glass-floating" id={detailsId}
    key={selectedId ?? 'local'} ref={detailRef}
    aria-labelledby={`${detailsId}-name`}>
    <div className="ecosystem-detail-device">
      <span className="ecosystem-detail-icon"><SetupIcon setup={selected ? computerSetup(selected.name) : setup} /></span>
      <div className="ecosystem-detail-name">
        <h2 id={`${detailsId}-name`}>{selected?.name ?? local.name}</h2>
        {selected && <span>RustDesk <code>{selected.id}</code></span>}
        {!selected && remote?.localId && <span>Seu ID RustDesk <code>{remote.localId}</code></span>}
        {!selected && !remote?.localId && setup && <span>Dispositivo atual</span>}
      </div>
    </div>
    <div className="ecosystem-actions">
      {selected ? <>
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
          {!native && <span>Cadastros disponíveis no aplicativo desktop</span>}
        </div>
      </div>
      <div className="ecosystem-tools">
        <div className="ecosystem-switch segmented-control glass-surface" data-selected={mode}
          role="group" aria-label="Visualização dos dispositivos">
          <button type="button" aria-pressed={mode === 'map'} onClick={() => setMode('map')}>
            <Icon name="map" /> Mapa
          </button>
          <button type="button" aria-pressed={mode === 'list'} onClick={() => setMode('list')}>
            <Icon name="list" /> Lista
          </button>
        </div>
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
      <Diagram local={local} computers={computers} selected={selectedId} detailsId={detailsId} motion={motion} onSelect={select} />
      {hasOverflow && <button className="text-link ecosystem-overflow" type="button" onClick={() => setMode('list')}>
        Ver todos os {computers.length} computadores
      </button>}
      {details}
      {message}
    </> : <ul className="ecosystem-list">
      {[local, ...computers].map(device => <li key={device.id ?? 'local'}>
        <DeviceButton device={device} selected={device.id === selectedId} detailsId={detailsId} onSelect={() => select(device.id)} />
        {device.id === selectedId && <>{details}{message}</>}
      </li>)}
    </ul>}
    {mode === 'list' && !showDetails && message}

    {editingSetup && <Dialog title="Identificar este computador" onCancel={() => setEditingSetup(false)}>
      <SetupPicker current={setup} onSelect={choice => {
        saveLocalSetup(choice);
        setSetup(choice);
        setEditingSetup(false);
      }} />
      <div className="sync-dialog-actions">
        <button className="ui-button" type="button" onClick={() => setEditingSetup(false)}>Cancelar</button>
      </div>
    </Dialog>}
    {removing && <RemoveComputerDialog computer={removing} busy={busy === 'remove'}
      error={feedback?.error ? feedback.text : undefined} onConfirm={removeSelected}
      onCancel={() => { setRemoving(null); setFeedback(null); }} />}
  </section>;
}
