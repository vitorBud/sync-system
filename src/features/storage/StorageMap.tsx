import { useEffect, useRef, useState } from 'react';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { storageApi, storageError, type Folder, type Point, type Spot } from './api';
import { growthText } from './text';
import { inside, squarify, trail } from './treemap';

/** Proporção da área do mapa. O CSS usa a mesma, para as áreas não distorcerem. */
const [WIDTH, HEIGHT] = [100, 42];

export function StorageMap({ folders }: { folders: Folder[] }) {
  const analyzed = folders.filter(folder => folder.analyzedAtUtcMs !== null);
  const [chosen, setChosen] = useState('');
  const folder = analyzed.find(item => item.id === chosen) ?? analyzed[0];
  if (!folder) return null;
  return <section className="module-panel glass-surface" aria-labelledby="storage-map-title">
    <div className="setting-row storage-first">
      <div><h2 id="storage-map-title">Mapa das pastas</h2><p>Quanto maior a área, mais espaço a pasta ocupa. Escolha uma para ver o que há dentro.</p></div>
      {analyzed.length > 1 && <label className="storage-field"><span className="sensitive-sr-only">Pasta mostrada no mapa</span>
        <select value={folder.id} onChange={event => setChosen(event.target.value)}>
          {analyzed.map(item => <option key={item.id} value={item.id}>{item.label}</option>)}
        </select></label>}
    </div>
    <Tiles key={`${folder.id}-${folder.analyzedAtUtcMs}`} folder={folder} />
    <h3 id="storage-growth-title">Ao longo do tempo</h3>
    <p>{growthText(folder.growth, formatDateTime)}</p>
    {folder.growth.length > 1 && <Growth points={folder.growth} />}
  </section>;
}

function Tiles({ folder }: { folder: Folder }) {
  const [map, setMap] = useState<Spot[]>();
  const [error, setError] = useState('');
  const [at, setAt] = useState(0);
  const area = useRef<HTMLUListElement>(null);
  const moved = useRef(false);
  useEffect(() => {
    let active = true;
    storageApi.map(folder.id).then(next => { if (active) setMap(next); }).catch(cause => { if (active) setError(storageError(cause)); });
    return () => { active = false; };
  }, [folder.id]);
  // Ao entrar ou voltar, o foco segue para o conteúdo novo.
  useEffect(() => { if (moved.current) area.current?.focus({ preventScroll: true }); }, [at]);
  if (error) return <p className="control-feedback" role="alert">{error}</p>;
  if (!map?.length) return <p className="module-note motion-loading" role="status">Abrindo o mapa…</p>;
  const go = (index: number) => { moved.current = true; setAt(index); };
  const name = (index: number) => index === 0 ? folder.label : map[index].name;
  const parts = inside(map, at);
  const total = map[at].bytes;
  return <>
    <nav className="storage-trail" aria-label="Caminho no mapa">
      {trail(map, at).map(index => index === at ? <strong key={index} aria-current="location"><PrivateText value={name(index)} /></strong>
        : <button key={index} type="button" onClick={() => go(index)}>{name(index)}</button>)}
      <small>{formatSize(total)}</small>
    </nav>
    <ul className="storage-map" ref={area} tabIndex={-1} aria-label={`O que ocupa espaço em ${name(at)}`} key={at}>
      {squarify(parts, WIDTH, HEIGHT).map(tile => {
        const spot = map[tile.index];
        const bytes = spot?.bytes ?? parts.at(-1)!.bytes;
        const title = spot ? spot.name : 'Arquivos soltos e pastas menores';
        const text = `${title}, ${formatSize(bytes)}, ${Math.round(bytes / total * 100)}%`;
        const place = { left: `${tile.x / WIDTH * 100}%`, top: `${tile.y / HEIGHT * 100}%`, width: `${tile.width / WIDTH * 100}%`, height: `${tile.height / HEIGHT * 100}%` };
        const open = spot && map.some(other => other.parent === tile.index);
        // Um rótulo cortado engana mais do que ajuda: áreas pequenas dizem o nome ao passar ou focar.
        const label = tile.width > 11 && tile.height > 7 && <span aria-hidden="true"><b>{title}</b><small>{formatSize(bytes)}</small></span>;
        return <li key={tile.index} style={place}>
          {open ? <button type="button" title={text} aria-label={`Abrir ${text}`} onClick={() => go(tile.index)}>{label}</button>
            : <div title={text} data-rest={!spot || undefined}><span className="sensitive-sr-only">{text}</span>{label}</div>}
        </li>;
      })}
    </ul>
  </>;
}

function Growth({ points }: { points: Point[] }) {
  const [near, setNear] = useState<number>();
  const first = points[0].atUtcMs;
  const span = Math.max(1, points[points.length - 1].atUtcMs - first);
  const top = Math.max(...points.map(point => point.bytes), 1);
  const x = (point: Point) => (point.atUtcMs - first) / span * 100;
  const y = (point: Point) => 100 - point.bytes / top * 88;
  const shown = points[near ?? points.length - 1];
  return <>
    <figure className="storage-growth" onPointerLeave={() => setNear(undefined)} onPointerMove={event => {
      const box = event.currentTarget.getBoundingClientRect();
      const at = (event.clientX - box.left) / box.width * 100;
      setNear(points.reduce((best, point, index) => Math.abs(x(point) - at) < Math.abs(x(points[best]) - at) ? index : best, 0));
    }}>
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        <path className="storage-growth-area" d={`M0 100 ${points.map(point => `L${x(point)} ${y(point)}`).join(' ')} L100 100Z`} />
        <path className="storage-growth-line" d={points.map((point, index) => `${index ? 'L' : 'M'}${x(point)} ${y(point)}`).join(' ')} />
      </svg>
      <span className="storage-growth-dot" aria-hidden="true" style={{ left: `${x(shown)}%`, top: `${y(shown)}%` }} />
      <figcaption>{formatDateTime(shown.atUtcMs)} · <strong>{formatSize(shown.bytes)}</strong></figcaption>
    </figure>
    <details className="storage-numbers"><summary>Ver os números</summary>
      <table><thead><tr><th scope="col">Análise</th><th scope="col">Espaço ocupado</th></tr></thead>
        <tbody>{[...points].reverse().map(point => <tr key={point.atUtcMs}><td>{formatDateTime(point.atUtcMs)}</td><td>{formatSize(point.bytes)}</td></tr>)}</tbody></table>
    </details>
  </>;
}
