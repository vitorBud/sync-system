import { useEffect, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { memoryApi, memoryErrorMessage } from './api';
import type { GraphicsAdapter, IndexDetail, IndexEntity, LocalVolume } from './indexTypes';
import { formatDateTime } from './time';

const labels: Record<string, string> = {
  origin: 'Origem da descoberta', platform: 'Plataforma', version: 'Versão', format: 'Categoria',
  publisher: 'Fabricante', identifier: 'Identificador',
  launcher: 'Biblioteca', status: 'Estado conhecido', architecture: 'Arquitetura', system: 'Sistema',
  systemVersion: 'Versão do sistema', processor: 'Processador', logicalCoresAvailable: 'Núcleos lógicos disponíveis',
  installedRamBytes: 'RAM instalada', usableRamBytes: 'RAM utilizável', availableRamBytes: 'RAM disponível',
  physicalCores: 'Núcleos físicos', volumeBytes: 'Capacidade do volume', usedVolumeBytes: 'Espaço utilizado',
  freeVolumeBytes: 'Espaço disponível',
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
    setError('');
    void memoryApi.indexDetail(entity.id).then(data => { if (active) setResult(data); })
      .catch(cause => { if (active) setError(memoryErrorMessage(cause, 'Não foi possível consultar esta informação.')); });
    return () => { active = false; };
  }, [entity.id, revision]);
  if (error) return <p role="alert" className="control-feedback">{error}</p>;
  if (!result) return <p role="status" className="motion-loading">Verificando a fonte…</p>;
  const item = result.entity;
  const adapters = Array.isArray(item.metadata?.adapters) ? item.metadata.adapters as GraphicsAdapter[] : [];
  const volumes = Array.isArray(item.metadata?.volumes) ? item.metadata.volumes as LocalVolume[] : [];
  return <>
    <dl className="memory-details">
      <div><dt>Fonte autorizada</dt><dd><PrivateText value={item.sourceLabel} /></dd></div>
      <div><dt>Disponibilidade</dt><dd>{{ available: 'Disponível', missing: 'Arquivo ausente', unavailable: 'Localização indisponível' }[result.availability]}</dd></div>
      {item.projectName && <div><dt>Projeto</dt><dd><PrivateText value={item.projectName} /> · Pasta autorizada</dd></div>}
      {item.byteSize !== null && <div><dt>Tamanho</dt><dd>{size(item.byteSize)}</dd></div>}
      {item.createdAtUtcMs !== null && <div><dt>Criação</dt><dd>{formatDateTime(item.createdAtUtcMs)}</dd></div>}
      {item.modifiedAtUtcMs !== null && <div><dt>Modificação</dt><dd>{formatDateTime(item.modifiedAtUtcMs)}</dd></div>}
      <div><dt>Descoberto em</dt><dd>{formatDateTime(item.discoveredAtUtcMs)}</dd></div>
      <div><dt>Última observação</dt><dd>{formatDateTime(item.observedAtUtcMs)}</dd></div>
      {Object.entries(item.metadata ?? {}).filter(([key]) => labels[key]).map(([key, value]) =>
        (typeof value === 'string' || typeof value === 'number') &&
        <div key={key}><dt>{labels[key]}</dt><dd>{key === 'identifier'
          ? <SensitiveValue kind="identifier" label={labels[key]} value={String(value)} />
          : typeof value === 'number' && key.endsWith('Bytes') ? size(value) : value}</dd></div>)}
      {item.kind === 'device' && <div><dt>GPU</dt><dd>{adapters.length === 0 ? 'Informação indisponível' :
        adapters.map((adapter, index) => <span key={adapter.name + index}>
          {index > 0 && <br />}{adapter.name}
          {adapter.unifiedMemory === true ? ' · Memória unificada' : adapter.dedicatedVideoBytes != null
            ? ' · ' + size(adapter.dedicatedVideoBytes) + ' dedicados' : ''}
        </span>)}</dd></div>}
      {volumes.map(volume => <div key={volume.name}><dt>Volume <PrivateText value={volume.name} /></dt>
        <dd>{size(volume.freeBytes)} livres · {size(volume.usedBytes)} usados · {size(volume.totalBytes)} no total</dd></div>)}
      {result.location && <div><dt>Localização</dt><dd><SensitiveValue kind="path" label="Localização do arquivo" value={result.location} /></dd></div>}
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
