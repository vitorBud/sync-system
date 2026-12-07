import { Dialog } from '../../components/Dialog';
import { Icon, type IconName } from '../../components/layout/Icon';
import { formatDateTime, formatDuration, formatTime } from './time';
import type { HistoryRecord } from './types';

const categoryStyles: Record<string, { label: string; icon: IconName }> = {
  app: { label: 'Aplicativos', icon: 'devices' },
  development: { label: 'Desenvolvimento', icon: 'code' },
  file: { label: 'Arquivos', icon: 'file' },
  download: { label: 'Downloads', icon: 'updates' },
  git: { label: 'Git', icon: 'branch' },
  automation: { label: 'Automações', icon: 'automations' },
  game: { label: 'Jogos', icon: 'games' },
};

const activityLabels: Record<string, string> = {
  app_used: 'Aplicativo utilizado',
  development_session: 'Sessão de desenvolvimento',
  file_created: 'Arquivo criado',
  file_modified: 'Arquivo modificado',
  download: 'Download',
  git_project: 'Projeto Git',
  git_commit: 'Commit',
  automation_executed: 'Automação executada',
  game_session: 'Sessão de jogo',
};

function labelFromIdentifier(value: string | null) {
  return value?.replaceAll(/[_-]+/g, ' ');
}

function title(record: HistoryRecord) {
  return (record.recordType && Object.hasOwn(activityLabels, record.recordType)
    ? activityLabels[record.recordType] : labelFromIdentifier(record.recordType))
    || (record.kind === 'session' ? 'Sessão de uso' : 'Atividade registrada');
}

function category(record: HistoryRecord) {
  return record.category && Object.hasOwn(categoryStyles, record.category)
    ? categoryStyles[record.category] : { label: labelFromIdentifier(record.category), icon: 'memory' as const };
}

function device(record: HistoryRecord) {
  return record.localDevice ? 'Este dispositivo' : 'Outro dispositivo';
}

export function MemoryRecord({ record, onOpen }: { record: HistoryRecord; onOpen: (record: HistoryRecord) => void }) {
  const duration = record.endedAtUtcMs === null ? null : formatDuration(record.startedAtUtcMs, record.endedAtUtcMs);
  return <button type="button" className="memory-record glass-surface" aria-haspopup="dialog" onClick={() => onOpen(record)}>
    <span className="memory-record-icon"><Icon name={category(record).icon} /></span>
    <span className="memory-record-copy">
      <strong>{title(record)}</strong>
      <small><time dateTime={new Date(record.startedAtUtcMs).toISOString()}>{formatTime(record.startedAtUtcMs)}</time>
        {duration ? ' · ' + duration : ''}</small>
      <small className="memory-record-device">{device(record)}</small>
    </span>
  </button>;
}

export function MemoryDetails({ record, onClose }: { record: HistoryRecord; onClose: () => void }) {
  return <Dialog title={title(record)} onCancel={onClose}>
    <dl className="memory-details">
      {category(record).label && <div><dt>Categoria</dt><dd>{category(record).label}</dd></div>}
      <div><dt>{record.kind === 'session' ? 'Início' : 'Horário'}</dt><dd>{formatDateTime(record.startedAtUtcMs)}</dd></div>
      {record.kind === 'session' && <div><dt>Término</dt>
        <dd>{record.endedAtUtcMs === null ? 'Sem término registrado' : formatDateTime(record.endedAtUtcMs)}</dd>
      </div>}
      {record.endedAtUtcMs !== null && <div><dt>Duração</dt><dd>{formatDuration(record.startedAtUtcMs, record.endedAtUtcMs)}</dd></div>}
      <div><dt>Dispositivo</dt><dd>{device(record)}</dd></div>
      {record.source && <div><dt>Origem</dt><dd>{labelFromIdentifier(record.source)}</dd></div>}
    </dl>
    <div className="sync-dialog-actions">
      <button className="ui-button" type="button" onClick={onClose}>Fechar</button>
    </div>
  </Dialog>;
}
