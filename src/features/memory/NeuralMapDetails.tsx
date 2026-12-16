import { useId, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryRecordInfo } from './MemoryRecord';
import { MemoryIndexDetail } from './MemoryIndexDetail';
import { SharedResults } from '../connect/SharedResults';
import { peerLabels } from '../connect/api';
import { relationLabels, type MapNode } from './neuralMapModel';
import { formatDateTime, formatDuration } from './time';
import type { HistoryRecord, Project } from './types';

const gameSources = { steam: 'Steam', epic: 'Epic Games', xbox: 'Xbox', folder: 'Pasta', manual: 'Cadastro manual' };

export function NeuralMapDetails({ node, onClose, onRecord, onProject, onNavigate, onManage, onGit, activeId, revision }: {
  node: MapNode; onClose: () => void; onRecord: (record: HistoryRecord) => void;
  onProject: (project: Project) => void; onNavigate: (page: 'devices' | 'games') => void; onManage: () => void;
  onGit: (project: Project) => void; activeId?: string;
  revision: number;
}) {
  const title = useId();
  const [feedback, setFeedback] = useState<{ text: string; failed?: true }>();
  const [busy, setBusy] = useState(false);

  async function openProject(project: Project, action: 'openFolder' | 'openEditor') {
    setBusy(true);
    setFeedback(undefined);
    try {
      await memoryApi.openProject(project.id, action);
      setFeedback({ text: action === 'openFolder' ? 'Pasta enviada ao explorador.' : 'Projeto enviado ao VS Code.' });
    } catch (error) {
      setFeedback({ text: memoryErrorMessage(error, 'Não foi possível abrir o projeto.'), failed: true });
    } finally {
      setBusy(false);
    }
  }

  const project = node.kind === 'project' ? node.project : undefined;
  return <section className="neural-details glass-surface" aria-labelledby={title} tabIndex={-1}>
    <header>
      <div><p className="neural-details-relation" data-relation={node.relation}>{relationLabels[node.relation]}</p>
        <h3 id={title}><PrivateText value={node.label} /></h3></div>
      <button type="button" className="icon-button" aria-label="Fechar detalhes" title="Fechar detalhes" onClick={onClose}>
        <Icon name="close" />
      </button>
    </header>
    {project && <>
      <dl className="memory-details">
        <div><dt>Última atividade</dt><dd>{project.lastActivityAtUtcMs === null ? 'Sem registro disponível' : formatDateTime(project.lastActivityAtUtcMs)}</dd></div>
        <div><dt>Git</dt><dd>{project.gitEnabled ? project.branch ?? 'Branch indisponível' : 'Leitura não autorizada'}</dd></div>
        {project.gitEnabled && project.stagedFiles !== null && <div><dt>Arquivos no índice Git</dt><dd>{project.stagedFiles}</dd></div>}
      </dl>
      <div className="memory-action-row">
        <button className="ui-button" type="button" disabled={busy} onClick={() => void openProject(project, 'openFolder')}>Abrir pasta</button>
        {project.editor && <button className="ui-button" type="button" disabled={busy}
          onClick={() => void openProject(project, 'openEditor')}>Abrir no editor</button>}
        <button className="ui-button" type="button" onClick={() => onProject(project)}>Ver histórico</button>
        {project.gitEnabled && <button className="ui-button" type="button" onClick={() => onGit(project)}>Consultar Git</button>}
        <button className="ui-button memory-quiet-action" type="button" onClick={onManage}>Gerenciar projetos</button>
      </div>
    </>}
    {node.kind === 'record' && <MemoryRecordInfo record={node.record} active={node.record.id === activeId} actions={
      <button className="ui-button" type="button" onClick={() => onRecord(node.record)}>Abrir no histórico</button>
    } />}
    {node.kind === 'indexed' && <MemoryIndexDetail entity={node.entity} revision={revision} />}
    {node.kind === 'group' && <p>{node.description}</p>}
    {node.kind === 'app' && <dl className="memory-details">
      <div><dt>Sessões nesta seleção</dt><dd>{node.records.length}</dd></div>
      <div><dt>Último registro</dt><dd>{formatDateTime(node.records[0].startedAtUtcMs)}</dd></div>
      {node.records.some(record => record.endedAtUtcMs !== null) && <div><dt>Tempo estimado em sessões encerradas</dt>
        <dd>{formatDuration(0, node.records.reduce((total, record) => total +
          Math.max(0, (record.endedAtUtcMs ?? record.startedAtUtcMs) - record.startedAtUtcMs), 0))}</dd></div>}
      <div><dt>Origem</dt><dd>{node.records[0].localDevice ? 'Este dispositivo' : 'Outro dispositivo'}</dd></div>
    </dl>}
    {node.kind === 'context' && <>
      <p>{node.context.entries.length} registros · {formatDateTime(node.context.from)}</p>
      <p>{node.context.grouping === 'time' ? 'Agrupamento de sessões próximas no mesmo dispositivo.'
        : node.context.confidence === 'confirmed' ? 'Registros associados ao mesmo projeto e dispositivo.'
        : node.context.confidence === 'suggested' ? 'Registros próximos no tempo com origem compatível.'
        : 'Atividade sem contexto de projeto identificado.'}</p>
      {node.context.entries.some(entry => entry.suggested) && <p>As sessões ligadas por horário aparecem como sugestões.</p>}
    </>}
    {node.kind === 'commit' && <dl className="memory-details">
      <div><dt>Hash</dt><dd><code>{node.commit.hash}</code></dd></div>
      <div><dt>Data do commit</dt><dd>{formatDateTime(node.commit.committedAtUtcMs)}</dd></div>
    </dl>}
    {node.kind === 'device' && <>
      <p>{node.local ? 'Instalação atual do SYNC' : 'Computador cadastrado · Conexão não verificada'}</p>
      {node.deviceName && <p><SensitiveValue kind="name" label="Nome do computador" value={node.deviceName} /></p>}
      {node.identifier && <dl className="memory-details"><div><dt>{node.local ? 'Identidade local' : 'ID RustDesk'}</dt>
        <dd><SensitiveValue kind={node.local ? 'identifier' : 'rustdesk'} label={node.local ? 'Identidade local' : 'ID RustDesk'}
          value={node.identifier} /></dd></div></dl>}
      <button className="ui-button" type="button" onClick={() => onNavigate('devices')}>Abrir Dispositivos</button>
    </>}
    {node.kind === 'sharedDevice' && <>
      <p><SensitiveValue kind="name" label="Nome do dispositivo pareado" value={node.peer.name} /></p>
      <p>{peerLabels[node.peer.state]}</p>
      <SharedResults fingerprint={node.peer.fingerprint} compact />
      <button className="ui-button" type="button" onClick={() => onNavigate('devices')}>Gerenciar dispositivo</button>
    </>}
    {node.kind === 'game' && <>
      <p>{gameSources[node.game.source]}{node.game.favorite && ' · Favorito'}</p>
      {node.game.detail && <p><PrivateText value={node.game.detail} /></p>}
      <button className="ui-button" type="button" onClick={() => onNavigate('games')}>Abrir Biblioteca</button>
    </>}
    {feedback && <p className="control-feedback" role={feedback.failed ? 'alert' : 'status'}>{feedback.text}</p>}
  </section>;
}
