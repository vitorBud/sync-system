import { Icon } from '../../components/layout/Icon';
import { formatDay, formatWeekday, localDay } from './time';

export function MemoryTimeNavigator({ day, onChange }: { day: Date; onChange: (day: Date) => void }) {
  const today = localDay();
  return <div className="memory-time">
    <p aria-live="polite"><span className="memory-time-label" key={day.getTime()}>{formatDay(day)}</span></p>
    <nav aria-label="Navegação por dia" className="memory-time-nav glass-surface">
      <button type="button" className="icon-button memory-day-arrow" aria-label="Dia anterior"
        onClick={() => onChange(localDay(day, -1))}><Icon name="chevron" /></button>
      {[-2, -1, 0, 1, 2].map(offset => {
        const date = localDay(day, offset);
        return <button key={date.getTime()} type="button" className="memory-day" aria-label={formatDay(date)}
          aria-current={offset === 0 ? 'date' : undefined} title={formatDay(date)} onClick={() => onChange(date)}>
          <span>{formatWeekday(date)}</span><strong>{date.getDate()}</strong>
        </button>;
      })}
      <button type="button" className="icon-button memory-day-arrow" aria-label="Dia seguinte"
        onClick={() => onChange(localDay(day, 1))}><Icon name="chevron" /></button>
      <button className="ui-button memory-today" type="button" aria-disabled={day.getTime() === today.getTime()}
        onClick={() => { if (day.getTime() !== today.getTime()) onChange(localDay()); }}>Hoje</button>
    </nav>
  </div>;
}
