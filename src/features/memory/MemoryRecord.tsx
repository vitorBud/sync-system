import { useEffect, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon, type IconName } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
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
  git_commit_identified: 'Commit identificado',
  git_branch_changed: 'Mudança de branch observada',
  git_reference_changed: 'Referência Git mudou',
  automation_executed: 'Automação executada',
  game_session: 'Sessão de jogo',
};

function labelFromIdentifier(value: string | null) {
  return value?.replaceAll(/[_-]+/g, ' ');
}

export function activityLabel(record: HistoryRecord) {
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
      <strong>{record.title || activityLabel(record)}</strong>
      {record.title && <small>{activityLabel(record)}</small>}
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
  const [reveal, setReveal] = useState<{ busy: boolean; error?: string }>({ busy: false });
  useEffect(() => {
    if (!files) return;
    let mounted = true;
    setLocation(undefined);
    void memoryApi.recordLocation(record.id).then(value => { if (mounted) setLocation(value); })
      .catch(() => { if (mounted) setLocation(null); });
    return () => { mounted = false; };
  }, [record.id, files]);
  const extension = files && record.title?.match(/[^.]+\.([^.]+)$/)?.[1];
  return <Dialog title={record.title || activityLabel(record)} onCancel={onClose}>
    <dl className="memory-details">
      {record.title && <div><dt>Atividade</dt><dd>{activityLabel(record)}</dd></div>}
      {category(record).label && <div><dt>Categoria</dt><dd>{category(record).label}</dd></div>}
      <div><dt>{record.kind === 'session' ? 'Início' : record.source === 'git' ? 'Observado em' : 'Horário'}</dt>
        <dd>{formatDateTime(record.startedAtUtcMs)}</dd></div>
      {record.kind === 'session' && <div><dt>Término</dt>
        <dd>{active ? 'Em utilização' : record.endedAtUtcMs === null ? 'Sem término registrado' : formatDateTime(record.endedAtUtcMs)}</dd>
      </div>}
      {record.endedAtUtcMs !== null && <div><dt>{record.source === 'foreground' ? 'Duração estimada' : 'Duração'}</dt><dd>{formatDuration(record.startedAtUtcMs, record.endedAtUtcMs)}</dd></div>}
      <div><dt>Dispositivo</dt><dd>{device(record)}</dd></div>
      {record.projectName && <div><dt>Projeto</dt><dd>{record.projectName}</dd></div>}
      {record.source === 'git' && <div><dt>Branch observada</dt><dd>{record.gitBranch ?? 'HEAD destacado'}</dd></div>}
      {record.recordType === 'git_branch_changed' && <div><dt>Branch anterior</dt><dd>{record.previousGitBranch ?? 'HEAD destacado'}</dd></div>}
      {record.commitHash && <div><dt>Hash do commit</dt><dd><code>{record.commitHash}</code></dd></div>}
      {record.committedAtUtcMs != null && <div><dt>Data do commit</dt><dd>{formatDateTime(record.committedAtUtcMs)}</dd></div>}
      {record.source && <div><dt>Origem</dt><dd>{record.source === 'foreground' ? 'Primeiro plano' : files
        ? 'Pasta autorizada' : labelFromIdentifier(record.source)}</dd></div>}
      {extension && <div><dt>Extensão</dt><dd>{extension}</dd></div>}
      {files && <div><dt>Localização</dt><dd>{location === undefined ? 'Verificando…' : location === null
        ? 'Localização indisponível ou sem autorização.' : <>{location.path}{!location.exists && <p>Arquivo ausente neste caminho.</p>}</>}</dd></div>}
    </dl>
    {reveal.error && <p className="control-feedback" role="alert">{reveal.error}</p>}
    <div className="sync-dialog-actions">
      {files && location?.exists && <button type="button" className="ui-button" disabled={reveal.busy} onClick={async () => {
        setReveal({ busy: true });
        try {
          await memoryApi.revealFile(record.id);
          setReveal({ busy: false });
        } catch (error) {
          setReveal({ busy: false, error: memoryErrorMessage(error, 'Não foi possível revelar o arquivo.') });
        }
      }}>{reveal.busy ? 'Abrindo…' : 'Mostrar no explorador'}</button>}
      <DialogDismiss className="ui-button">Fechar</DialogDismiss>
    </div>
  </Dialog>;
}
