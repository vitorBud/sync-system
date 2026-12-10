import { useEffect, useState } from 'react';
import { memoryApi, memoryErrorMessage } from './api';
import type { IndexDetail, IndexEntity } from './indexTypes';
import { formatDateTime } from './time';

const labels: Record<string, string> = {
  origin: 'Origem da descoberta', platform: 'Plataforma', version: 'Versão', format: 'Formato',
  launcher: 'Biblioteca', status: 'Estado conhecido', architecture: 'Arquitetura', system: 'Sistema',
  systemVersion: 'Versão do sistema', processor: 'Processador', logicalCoresAvailable: 'Núcleos lógicos disponíveis',
  installedRamBytes: 'RAM instalada', availableRamBytes: 'RAM disponível', volumeBytes: 'Capacidade do volume',
  freeVolumeBytes: 'Espaço disponível', gpu: 'GPU',
};

function size(value: number) {
  const unit = value >= 2 ** 30 ? [2 ** 30, 'GiB'] as const : value >= 2 ** 20 ? [2 ** 20, 'MiB'] as const
    : value >= 1024 ? [1024, 'KiB'] as const : [1, 'bytes'] as const;
  return (value / unit[0]).toLocaleString('pt-BR', { maximumFractionDigits: 1 }) + ' ' + unit[1];
}

export function MemoryIndexDetail({ entity, revision }: { entity: IndexEntity; revision: number }) {
  const [result, setResult] = useState<IndexDetail>();
  const [error, setError] = useState('');
  const [feedback, setFeedback] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    setResult(undefined);
    setError('');
    void memoryApi.indexDetail(entity.id).then(data => { if (active) setResult(data); })
      .catch(cause => { if (active) setError(memoryErrorMessage(cause, 'Não foi possível consultar esta informação.')); });
    return () => { active = false; };
  }, [entity.id, revision]);
  if (error) return <p role="alert" className="control-feedback">{error}</p>;
  if (!result) return <p role="status" className="motion-loading">Verificando a fonte…</p>;
  const item = result.entity;
  return <>
    <dl className="memory-details">
      <div><dt>Fonte autorizada</dt><dd>{item.sourceLabel}</dd></div>
      <div><dt>Disponibilidade</dt><dd>{{ available: 'Disponível', missing: 'Arquivo ausente', unavailable: 'Localização indisponível' }[result.availability]}</dd></div>
      {item.projectName && <div><dt>Projeto</dt><dd>{item.projectName} · Pasta autorizada</dd></div>}
      {item.byteSize !== null && <div><dt>Tamanho</dt><dd>{size(item.byteSize)}</dd></div>}
      {item.createdAtUtcMs !== null && <div><dt>Criação</dt><dd>{formatDateTime(item.createdAtUtcMs)}</dd></div>}
      {item.modifiedAtUtcMs !== null && <div><dt>Modificação</dt><dd>{formatDateTime(item.modifiedAtUtcMs)}</dd></div>}
      <div><dt>Descoberto em</dt><dd>{formatDateTime(item.discoveredAtUtcMs)}</dd></div>
      <div><dt>Última observação</dt><dd>{formatDateTime(item.observedAtUtcMs)}</dd></div>
      {Object.entries(item.metadata ?? {}).filter(([key, value]) => value !== null && labels[key]).map(([key, value]) =>
        <div key={key}><dt>{labels[key]}</dt><dd>{typeof value === 'number' && key.endsWith('Bytes') ? size(value) : value}</dd></div>)}
      {result.location && <div><dt>Localização</dt><dd>{result.location}</dd></div>}
    </dl>
    {result.location && <button type="button" className="ui-button" disabled={busy} onClick={async () => {
      setFeedback('');
      setBusy(true);
      try { await memoryApi.revealIndexedFile(item.id); setFeedback('Arquivo enviado ao explorador.'); }
      catch (cause) { setFeedback(memoryErrorMessage(cause, 'Não foi possível mostrar o arquivo.')); }
      finally { setBusy(false); }
    }}>Mostrar no explorador</button>}
    {feedback && <p role="status">{feedback}</p>}
  </>;
}
