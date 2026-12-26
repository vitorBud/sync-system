import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Icon, type IconName } from '../../components/layout/Icon';
import type { PanelView } from '../../components/layout/navigation';
import { SyncOrb } from '../../components/SyncOrb/SyncOrb';
import { deviceAvailability, type ConnectionAttempt, type RemoteDevice } from '../../core/connectivity';
import { SetupIcon, type Setup } from './LocalSetup';
import { mapCapacity, placeConstellation, type Link } from './constellation';

export type MapDevice = RemoteDevice & { setup?: Setup; attempt?: ConnectionAttempt; links: Link[] };
type Module = { id: PanelView; label: string; icon: IconName; state: string; on: boolean };

/** Largura a partir da qual a legenda e os números ficam ao lado do mapa. */
const WIDE = 780;
const PANELS = 212;

const at = ({ x, y }: { x: number; y: number }) => ({ '--x': `${x.toFixed(1)}px`, '--y': `${y.toFixed(1)}px` }) as CSSProperties;

/** Poeira de fundo: posições fixas, sem linhas, para nunca parecer um computador ou uma ligação. */
const dust = Array.from({ length: 46 }, (_, index) => {
  const random = (salt: number) => { const x = Math.sin(index * 78.233 + salt) * 43758.5453; return x - Math.floor(x); };
  return { x: random(1) * 100, y: random(2) * 100, r: 0.6 + random(3) * 1.1, o: 0.1 + random(4) * 0.22 };
});

const octagon = (radius: number) => Array.from({ length: 8 }, (_, index) => {
  const angle = (index + 0.5) * Math.PI / 4;
  return `${(Math.cos(angle) * radius).toFixed(2)},${(Math.sin(angle) * radius).toFixed(2)}`;
}).join(' ');

const thisComputer = 'Este computador';

/** Linha entre duas bordas, para não atravessar os nós. */
function between(from: { x: number; y: number }, to: { x: number; y: number }, start: number, end: number) {
  const length = Math.hypot(to.x - from.x, to.y - from.y) || 1;
  const [ux, uy] = [(to.x - from.x) / length, (to.y - from.y) / length];
  return `M ${(from.x + ux * start).toFixed(1)} ${(from.y + uy * start).toFixed(1)} L ${(to.x - ux * end).toFixed(1)} ${(to.y - uy * end).toFixed(1)}`;
}

export function Constellation({ local, computers, modules, selected, detailsId, facts, onSelect, onNavigate, onAdd, onShowList }: {
  local: { label: string; setup?: Setup };
  computers: MapDevice[];
  modules: readonly Module[];
  /** null é este computador. undefined deixa o mapa sem seleção. */
  selected: string | null | undefined;
  detailsId: string;
  facts: { icon: IconName; label: string; value: string }[];
  onSelect: (id: string | null) => void;
  onNavigate: (view: PanelView) => void;
  onAdd?: () => void;
  onShowList: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const map = ref.current;
    if (!map) return;
    const measure = () => setSize(current => current.width === map.clientWidth && current.height === map.clientHeight
      ? current : { width: map.clientWidth, height: map.clientHeight });
    measure();
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : null;
    observer?.observe(map);
    window.addEventListener('resize', measure);
    return () => { observer?.disconnect(); window.removeEventListener('resize', measure); };
  }, []);

  const wide = size.width >= WIDE;
  const shown = computers.slice(0, mapCapacity(size.height));
  const counts = shown.map(device => device.links.length).join();
  const place = useMemo(() => placeConstellation({
    ...size, inset: wide ? PANELS : 0, modules: modules.length, links: counts ? counts.split(',').map(Number) : [],
  }), [size, wide, modules.length, counts]);
  const { core } = place;
  const hidden = computers.length - shown.length;

  return <div className="constellation" ref={ref} role="group" aria-label="Mapa dos seus computadores">
    {size.width > 0 && <>
      <svg className="constellation-lines" aria-hidden="true" focusable="false" viewBox={`0 0 ${size.width} ${size.height}`}>
        {dust.map((speck, index) => <circle key={index} className="constellation-dust" cx={speck.x / 100 * size.width}
          cy={speck.y / 100 * size.height} r={speck.r} opacity={speck.o} />)}
        {modules.map((module, index) => <path key={module.id} className="constellation-spoke" data-on={module.on || undefined}
          d={between(core, place.modules[index], core.r + 4, 17)} />)}
        {shown.map((device, index) => {
          const node = place.computers[index];
          const { state } = deviceAvailability(device, device.attempt);
          const path = between(core, node, core.r + 4, 18);
          return <g key={device.id} className="constellation-link" data-state={state} data-selected={device.id === selected || undefined}>
            {node.links.map((link, order) => <path key={device.links[order].id} className="constellation-branch" d={between(node, link, 17, 11)} />)}
            <path d={path} />
            {/* Pulsos só com comunicação confirmada pelo Connect. */}
            {device.peer?.state === 'online' && <path className="constellation-flow" pathLength={200} d={path} />}
          </g>;
        })}
      </svg>

      <button className="constellation-core" type="button" style={{ ...at(core), '--r': `${core.r}px` } as CSSProperties}
        aria-pressed={selected === null} aria-controls={selected === null ? detailsId : undefined} onClick={() => onSelect(null)}>
        <span className="constellation-orb"><SyncOrb /></span>
        <span className="constellation-core-copy"><strong>{local.label}</strong>{local.label !== thisComputer && <small>{thisComputer}</small>}</span>
      </button>

      {modules.map((module, index) => <button key={module.id} className="constellation-module" type="button" style={at(place.modules[index])}
        data-on={module.on || undefined} onClick={() => onNavigate(module.id)}>
        <span className="constellation-copy"><strong>{module.label}</strong><small>{module.state}</small></span>
        <span className="constellation-dot"><Icon name={module.icon} /></span>
      </button>)}

      {shown.map((device, index) => {
        const node = place.computers[index];
        const current = deviceAvailability(device, device.attempt);
        return <button key={device.id} className="constellation-computer" type="button" style={at(node)} data-state={current.state}
          aria-pressed={device.id === selected} aria-controls={device.id === selected ? detailsId : undefined}
          aria-description={device.links.length ? `Ligado entre vocês: ${device.links.map(link => link.text).join('. ')}` : undefined}
          onClick={() => onSelect(device.id)}>
          <span className="constellation-ring">
            <svg viewBox="-20 -20 40 40" aria-hidden="true" focusable="false"><polygon points={octagon(17)} /></svg>
            <SetupIcon setup={device.setup} />
          </span>
          {node.links.map((link, order) => <span key={device.links[order].id} className="constellation-satellite" aria-hidden="true"
            title={device.links[order].text} style={at({ x: link.x - node.x, y: link.y - node.y })}><Icon name={device.links[order].icon} /></span>)}
          <span className="constellation-copy"><strong>{device.label}</strong><small>{current.label}</small></span>
        </button>;
      })}

      {!computers.length && onAdd && <button className="constellation-computer constellation-empty" type="button" onClick={onAdd}
        style={at({ x: core.x + core.r + Math.max(70, (size.width - core.x) * 0.24), y: core.y })}>
        <span className="constellation-ring">
          <svg viewBox="-20 -20 40 40" aria-hidden="true" focusable="false"><polygon points={octagon(17)} /></svg><Icon name="add" />
        </span>
        <span className="constellation-copy"><strong>Adicionar</strong><small>O computador aparece aqui</small></span>
      </button>}
    </>}

    <div className="constellation-facts">
      <div className="constellation-panel-title" aria-hidden="true">Agora</div>
      <dl>{facts.map(fact => <div key={fact.label}><dt><Icon name={fact.icon} />{fact.label}</dt><dd>{fact.value}</dd></div>)}</dl>
    </div>
    <ul className="constellation-legend" aria-label="Legenda do mapa">
      <li data-kind="core">Este computador</li>
      <li data-kind="online">Respondeu ao Connect</li>
      <li data-kind="unknown">Sem comunicação confirmada</li>
      <li data-kind="link">Função ligada entre os dois</li>
    </ul>
    {hidden > 0 && <button className="text-link constellation-more" type="button" onClick={onShowList}>
      Ver todos os {computers.length} computadores
    </button>}
  </div>;
}
