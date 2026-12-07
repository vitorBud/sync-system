import { useEffect, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { Icon, type IconName } from '../../components/layout/Icon';
import { memoryApi } from './api';
import { formatDateTime, formatDuration, formatTime } from './time';
import type { FileLocation, HistoryRecord } from './types';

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
  file_changed: 'Alteração detectada',
  file_renamed: 'Arquivo renomeado',
  file_moved: 'Arquivo movimentado',
  file_removed: 'Arquivo excluído',
  new_in_downloads: 'Novo arquivo em Downloads',
  download: 'Download',
  git_project: 'Projeto Git',
  git_commit: 'Commit',
  automation_executed: 'Automação executada',
  game_session: 'Sessão de jogo',
};

function labelFromIdentifier(value: string | null) {
  return value?.replaceAll(/[_-]+/g, ' ');
}

function activity(record: HistoryRecord) {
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

export function MemoryRecord({ record, onOpen, active }: {
  record: HistoryRecord; onOpen: (record: HistoryRecord) => void; active?: boolean;
}) {
  const duration = record.endedAtUtcMs === null ? null : formatDuration(record.startedAtUtcMs, record.endedAtUtcMs);
  return <button type="button" className="memory-record glass-surface" aria-haspopup="dialog" onClick={() => onOpen(record)}>
    <span className="memory-record-icon"><Icon name={category(record).icon} /></span>
    <span className="memory-record-copy">
      <strong>{record.title || activity(record)}</strong>
      {record.title && <small>{activity(record)}</small>}
      <small><time dateTime={new Date(record.startedAtUtcMs).toISOString()}>{formatTime(record.startedAtUtcMs)}</time>
        {record.endedAtUtcMs !== null ? ' – ' + formatTime(record.endedAtUtcMs) : ''}
        {duration ? ' · ' + duration : ''}</small>
      <small className="memory-record-device" data-active={active || undefined}>{active ? 'Em utilização' : device(record)}</small>
    </span>
  </button>;
}

export function MemoryDetails({ record, onClose, active }: { record: HistoryRecord; onClose: () => void; active?: boolean }) {
  const files = record.source === 'filesystem';
  const [location, setLocation] = useState<FileLocation | null>();
  useEffect(() => {
    if (!files) return;
    let mounted = true;
    setLocation(undefined);
    void memoryApi.recordLocation(record.id).then(value => { if (mounted) setLocation(value); })
      .catch(() => { if (mounted) setLocation(null); });
    return () => { mounted = false; };
  }, [record.id, files]);
  const extension = files && record.title?.match(/[^.]+\.([^.]+)$/)?.[1];
  return <Dialog title={record.title || activity(record)} onCancel={onClose}>
    <dl className="memory-details">
      {record.title && <div><dt>Atividade</dt><dd>{activity(record)}</dd></div>}
      {category(record).label && <div><dt>Categoria</dt><dd>{category(record).label}</dd></div>}
      <div><dt>{record.kind === 'session' ? 'Início' : 'Horário'}</dt><dd>{formatDateTime(record.startedAtUtcMs)}</dd></div>
      {record.kind === 'session' && <div><dt>Término</dt>
        <dd>{active ? 'Em utilização' : record.endedAtUtcMs === null ? 'Sem término registrado' : formatDateTime(record.endedAtUtcMs)}</dd>
      </div>}
      {record.endedAtUtcMs !== null && <div><dt>{record.source === 'foreground' ? 'Duração estimada' : 'Duração'}</dt><dd>{formatDuration(record.startedAtUtcMs, record.endedAtUtcMs)}</dd></div>}
      <div><dt>Dispositivo</dt><dd>{device(record)}</dd></div>
      {record.source && <div><dt>Origem</dt><dd>{record.source === 'foreground' ? 'Primeiro plano' : files
        ? 'Pasta autorizada' : labelFromIdentifier(record.source)}</dd></div>}
      {extension && <div><dt>Extensão</dt><dd>{extension}</dd></div>}
      {files && <div><dt>Localização</dt><dd>{location === undefined ? 'Verificando…' : location === null
        ? 'Localização indisponível ou sem autorização.' : <>{location.path}{!location.exists && <p>Arquivo ausente neste caminho.</p>}</>}</dd></div>}
    </dl>
    <div className="sync-dialog-actions">
      <button className="ui-button" type="button" onClick={onClose}>Fechar</button>
    </div>
  </Dialog>;
}
