import { useEffect, useState, type ReactNode } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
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
  git_worktree_changed: 'Alterações locais do Git mudaram',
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

export function recordCategoryLabel(record: HistoryRecord) {
  return category(record).label ?? 'Outras atividades';
}

function device(record: HistoryRecord) {
  return record.localDevice ? 'Este dispositivo' : 'Outro dispositivo';
}

function Highlight({ title, term }: { title: string; term?: string }) {
  const start = term ? title.toLocaleLowerCase().indexOf(term.toLocaleLowerCase()) : -1;
  if (start < 0 || !term) return title;
  return <>{title.slice(0, start)}<mark>{title.slice(start, start + term.length)}</mark>{title.slice(start + term.length)}</>;
}

export function MemoryRecord({ record, onOpen, active, term, showDate, inlineDetails }: {
  record: HistoryRecord; onOpen: (record: HistoryRecord) => void; active?: boolean; term?: string; showDate?: boolean; inlineDetails?: boolean;
}) {
  const duration = record.endedAtUtcMs === null ? null : formatDuration(record.startedAtUtcMs, record.endedAtUtcMs);
  return <button type="button" className="memory-record glass-surface" aria-haspopup={inlineDetails ? undefined : 'dialog'} onClick={() => onOpen(record)}>
    <span className="memory-record-icon"><Icon name={category(record).icon} /></span>
    <span className="memory-record-copy">
      <strong><Highlight title={maskedText(record.title || activityLabel(record))} term={term} /></strong>
      {record.title && <small>{activityLabel(record)}</small>}
      <small><time dateTime={new Date(record.startedAtUtcMs).toISOString()}>{showDate
        ? formatDateTime(record.startedAtUtcMs) : formatTime(record.startedAtUtcMs)}</time>
        {record.endedAtUtcMs !== null ? ' – ' + formatTime(record.endedAtUtcMs) : ''}
        {duration ? ' · ' + duration : ''}</small>
      <small className="memory-record-device" data-active={active || undefined}>{active ? 'Em utilização' : device(record)}</small>
    </span>
  </button>;
}

export function MemoryDetails({ record, onClose, active, onMap }: {
  record: HistoryRecord; onClose: () => void; active?: boolean; onMap?: (record: HistoryRecord) => void;
}) {
  return <Dialog title={<PrivateText value={record.title || activityLabel(record)} />} onCancel={onClose}>
    {close => <MemoryRecordInfo record={record} active={active} actions={<>
      {onMap && <button type="button" className="ui-button" onClick={() => close(() => onMap(record))}>Ver no mapa</button>}
      <DialogDismiss className="ui-button">Fechar</DialogDismiss>
    </>} />}
  </Dialog>;
}

export function MemoryRecordInfo({ record, active, actions }: { record: HistoryRecord; active?: boolean; actions?: ReactNode }) {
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
  return <>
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
      {record.projectName && <div><dt>Projeto</dt><dd><PrivateText value={record.projectName} /></dd></div>}
      {record.source === 'git' && <div><dt>Branch observada</dt><dd><PrivateText value={record.gitBranch ?? 'HEAD destacado'} /></dd></div>}
      {record.recordType === 'git_branch_changed' && <div><dt>Branch anterior</dt><dd><PrivateText value={record.previousGitBranch ?? 'HEAD destacado'} /></dd></div>}
      {record.commitHash && <div><dt>Hash do commit</dt><dd><code>{record.commitHash}</code></dd></div>}
      {record.committedAtUtcMs != null && <div><dt>Data do commit</dt><dd>{formatDateTime(record.committedAtUtcMs)}</dd></div>}
      {record.source && <div><dt>Origem</dt><dd>{record.source === 'foreground' ? 'Primeiro plano' : files
        ? 'Pasta autorizada' : labelFromIdentifier(record.source)}</dd></div>}
      {extension && <div><dt>Extensão</dt><dd>{extension}</dd></div>}
      {files && <div><dt>Localização</dt><dd>{location === undefined ? 'Verificando…' : location === null
        ? 'Localização indisponível ou sem autorização.' : <>
          <SensitiveValue kind="path" label="Localização do arquivo" value={location.path} />
          {!location.exists && <p>Arquivo ausente neste caminho.</p>}</>}</dd></div>}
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
      {actions}
    </div>
  </>;
}
