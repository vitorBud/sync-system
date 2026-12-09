import type { HistoryCursor, HistoryQuery } from './types.ts';

export function localDay(date = new Date(), offset = 0) {
  const day = new Date(date);
  day.setHours(12, 0, 0, 0);
  day.setDate(day.getDate() + offset);
  day.setHours(0, 0, 0, 0);
  return day;
}

export function historyForDay(day: Date, after: HistoryCursor | null = null, days = 1): HistoryQuery {
  return { fromUtcMs: localDay(day, 1 - days).getTime(), toUtcMs: localDay(day, 1).getTime(), limit: 24, after };
}

const dayLabel = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'full' });
const weekdayLabel = new Intl.DateTimeFormat('pt-BR', { weekday: 'short' });
const clockLabel = new Intl.DateTimeFormat('pt-BR', { hour: '2-digit', minute: '2-digit' });
const dateTimeLabel = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'short', timeStyle: 'short' });

export const formatDay = (date: Date) => dayLabel.format(date);
export const formatWeekday = (date: Date) => weekdayLabel.format(date).replace('.', '');
export const formatTime = (value: number) => clockLabel.format(value);
export const formatDateTime = (value: number) => dateTimeLabel.format(value);

export function formatDuration(start: number, end: number) {
  const seconds = Math.floor((end - start) / 1000);
  if (seconds < 1) return 'Menos de 1 s';
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return [hours && hours + ' h', minutes && minutes + ' min', !hours && !minutes && seconds + ' s']
    .filter(Boolean).join(' ');
}
