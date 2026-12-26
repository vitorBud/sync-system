import { formatSize } from '../connect/transferText';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatDateTime } from '../memory/time';
import type { Library, Title } from './api';
import { count, durationText, gamesText, ordered, sourceNames, sourceOrder, type Order } from './text';

function Bars({ rows, label }: { rows: { key: string; name: string; value: number; text: string }[]; label: string }) {
  const most = Math.max(...rows.map(row => row.value), 1);
  return <dl className="game-bars" aria-label={label}>
    {rows.map(row => <div key={row.key}><dt><PrivateText value={row.name} /></dt>
      <dd><span aria-hidden="true"><i style={{ width: `${Math.max(1, row.value / most * 100)}%` }} /></span>{row.text}</dd></div>)}
  </dl>;
}

function Most({ titles, order, value, text }: { titles: readonly Title[]; order: Order; value: (title: Title) => number; text: (value: number) => string }) {
  const rows = ordered(titles.filter(title => value(title) > 0), order).slice(0, 5)
    .map(title => ({ key: title.key, name: title.name, value: value(title), text: text(value(title)) }));
  // Uma barra sozinha não compara nada.
  return rows.length > 1 ? <Bars rows={rows} label="Os cinco primeiros" /> : null;
}

/** Steam e medição própria nunca são somadas: podem contar a mesma partida. */
export function GameStats({ library, onOpenStorage, onOpenSettings }: { library: Library; onOpenStorage: () => void; onOpenSettings: () => void }) {
  const { totals, titles } = library;
  const measuring = library.measuringSinceUtcMs !== null;
  const sources = sourceOrder.flatMap(source => totals.bySource[source]
    ? [{ key: source, name: sourceNames[source], value: totals.bySource[source], text: String(totals.bySource[source]) }] : []);
  return <div className="game-stats">
    <section className="module-panel glass-surface" aria-labelledby="stats-here">
      <h2 id="stats-here">Neste computador</h2>
      <p className="game-figure"><strong>{gamesText(totals.here)}</strong></p>
      {sources.length > 1 && <Bars rows={sources} label="Cópias por plataforma" />}
    </section>
    <section className="module-panel glass-surface" aria-labelledby="stats-size">
      <h2 id="stats-size">Espaço em disco</h2>
      <p className="game-figure"><strong>{formatSize(totals.sizeBytes)}</strong></p>
      {totals.unsizedCopies > 0 && <p>{count(totals.unsizedCopies, 'cópia ficou', 'cópias ficaram')} fora da soma, sem espaço conhecido. Abra o jogo e use Medir espaço.</p>}
      <Most titles={titles} order="size" value={title => title.sizeBytes ?? 0} text={formatSize} />
      <button type="button" className="ui-button" onClick={onOpenStorage}>Abrir Armazenamento</button>
    </section>
    <section className="module-panel glass-surface" aria-labelledby="stats-steam">
      <h2 id="stats-steam">Horas informadas pela Steam</h2>
      {totals.steamMinutes === null ? <><p>Conecte a sua conta para ver as horas e as conquistas.</p>
        <button type="button" className="ui-button" onClick={onOpenSettings}>Ir para Ajustes</button></> : <>
        <p className="game-figure"><strong>{durationText(totals.steamMinutes * 60)}</strong><small>em {gamesText(totals.steamGames)} da conta, instalados ou não</small></p>
        {library.steam?.readAtUtcMs != null && <p>Consulta de {formatDateTime(library.steam.readAtUtcMs)}.</p>}
        <Most titles={titles} order="steam" value={title => title.steam?.minutes ?? 0} text={minutes => durationText(minutes * 60)} /></>}
    </section>
    <section className="module-panel glass-surface" aria-labelledby="stats-measured">
      <h2 id="stats-measured">Tempo medido pelo SYNC</h2>
      {!measuring && !totals.measuredSeconds ? <><p>A medição está desligada. Ela só conta o que for jogado neste computador depois de ligada.</p>
        <button type="button" className="ui-button" onClick={onOpenSettings}>Ir para Ajustes</button></> : <>
        <p className="game-figure"><strong>{durationText(totals.measuredSeconds)}</strong><small>{durationText(totals.measuredWeekSeconds)} nos últimos 7 dias</small></p>
        <p>{measuring ? `Medindo desde ${formatDateTime(library.measuringSinceUtcMs!)}, com o SYNC aberto.` : 'A medição está desligada. Estes registros são de antes.'} Não some com as horas da Steam: podem ser as mesmas partidas.</p>
        <Most titles={titles} order="measured" value={title => title.measured?.seconds ?? 0} text={durationText} /></>}
    </section>
  </div>;
}
