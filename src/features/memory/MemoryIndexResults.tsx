import { useEffect, useState } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import type { IndexEntity, IndexKind, IndexPage, IndexQuery } from './indexTypes';
import { formatDateTime } from './time';
import type { MemoryFilter } from './types';

export function MemoryIndexResults({ filter, kind, revision, onOpen }: {
  filter: MemoryFilter; kind?: IndexKind; revision: number; onOpen: (entity: IndexEntity) => void;
}) {
  const [page, setPage] = useState<IndexPage>();
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState('');
  const [retry, setRetry] = useState(0);
  const [loading, setLoading] = useState(true);
  const category = filter.category;

  useEffect(() => {
    if (category === 'git' || category === 'download') return;
    let active = true;
    setLoading(true);
    const query: IndexQuery = { term: filter.term, projectId: filter.projectId ?? undefined,
      kind: kind ?? (category === 'file' ? 'files' : category === 'app' ? 'applications' : undefined), offset, limit: 12 };
    void memoryApi.indexSearch(query).then(result => {
      if (active) { setPage(result); setError(''); }
    }).catch(cause => {
      if (active) setError(memoryErrorMessage(cause, 'O índice pessoal está indisponível.'));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [category, kind, filter.projectId, filter.term, revision, offset, retry]);

  if (category === 'git' || category === 'download') return null;
  return <section className="memory-results" aria-label="Informações indexadas">
    <h3>Índice pessoal</h3>
    {error && <div><p role="alert">{error}</p><button type="button" className="ui-button"
      onClick={() => { setError(''); setRetry(value => value + 1); }}>Tentar novamente</button></div>}
    {!page && !error && <p role="status" className="motion-loading">Pesquisando metadados locais…</p>}
    {page?.entities.length === 0 && <p role="status">Nenhuma informação indexada para esta consulta.</p>}
    {page && <ul className="memory-record-list">
      {page.entities.map(item => <li key={item.id}>
        <button className="memory-record glass-surface" type="button" onClick={() => onOpen(item)}>
          <span className="memory-record-icon"><Icon name={item.kind === 'files' ? 'file' : item.kind === 'games' ? 'games' : 'devices'} /></span>
          <span className="memory-record-copy">
            <strong>{maskedText(item.name)}</strong>
            <small>{typeof item.metadata?.format === 'string' && `${item.metadata.format} · `}
              {maskedText(item.sourceLabel)}{item.projectName && ` · ${maskedText(item.projectName)}`}</small>
            <small>{item.available ? formatDateTime(item.modifiedAtUtcMs ?? item.observedAtUtcMs) : 'Disponibilidade a verificar'}</small>
          </span>
        </button>
      </li>)}
    </ul>}
    {(offset > 0 || page?.nextOffset != null) && <div className="memory-action-row">
      <button type="button" className="ui-button" disabled={loading || offset === 0} onClick={() => setOffset(value => Math.max(0, value - 12))}>Anteriores</button>
      <button type="button" className="ui-button" disabled={loading || page?.nextOffset == null}
        onClick={() => { if (page?.nextOffset != null) setOffset(page.nextOffset); }}>Mais resultados do índice</button>
    </div>}
  </section>;
}
