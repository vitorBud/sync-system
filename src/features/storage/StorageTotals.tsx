import { formatSize } from '../connect/transferText';
import type { Sizes, Space, Tallies } from './api';
import { categoryNames, groups, itemsText, ranked } from './text';

/** Discos sem nome: só se é o do sistema. */
export function Disks({ disks }: { disks: Space[] }) {
  return <ul className="storage-disks">
    {disks.map((disk, index) => {
      const used = disk.total - disk.free;
      const share = disk.total ? used / disk.total : 0;
      return <li key={index}>
        <div><strong>{disk.system ? 'Disco do sistema' : disks.length > 2 ? `Outro disco ${index}` : 'Outro disco'}</strong>
          <span>{formatSize(disk.free)} livres de {formatSize(disk.total)}</span></div>
        <span className="storage-meter" role="img" aria-label={`${Math.round(share * 100)}% ocupado`} data-full={share > .9 || undefined}>
          <i style={{ width: `${share * 100}%` }} /></span>
        <small>{Math.round(share * 100)}% ocupado{share > .9 ? ' · Quase cheio' : ''}</small>
      </li>;
    })}
  </ul>;
}

export function Categories({ sizes }: { sizes: Sizes }) {
  const list = ranked(sizes);
  const top = list[0]?.[1] ?? 1;
  return <dl className="storage-categories">
    {list.map(([category, bytes]) => <div key={category}>
      <dt>{categoryNames[category]}</dt>
      <dd><span className="storage-bar" aria-hidden="true"><i style={{ width: `${Math.max(bytes / top * 100, .5)}%` }} /></span>{formatSize(bytes)}</dd>
    </div>)}
  </dl>;
}

export function GroupTotals({ tallies }: { tallies: Tallies }) {
  return <dl className="storage-groups">
    {groups.map(({ id, name }) => {
      const tally = tallies[id];
      return <div key={id}><dt>{name}</dt>
        <dd><strong>{formatSize(tally?.used ?? 0)}</strong><small>{itemsText(tally?.items ?? 0)}</small></dd></div>;
    })}
  </dl>;
}
