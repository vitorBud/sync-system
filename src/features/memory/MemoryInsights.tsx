import { useEffect, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { memoryApi, memoryErrorMessage } from './api';
import { formatDuration, historyForDay, localDay } from './time';
import type { MemoryFilter, MemoryRank, MemorySummary } from './types';

function Ranking({ title, entries, nouns }: { title: string; entries: MemoryRank[]; nouns: readonly [string, string] }) {
  const largest = Math.max(1, ...entries.map(entry => entry.count));
  return <section className="memory-insight-rank">
    <h3>{title}</h3>
    {!entries.length && <p>Sem registros deste tipo no período.</p>}
    <ol>{entries.map((entry, index) => <li key={entry.name + ':' + index}>
      <div><strong><PrivateText value={entry.name} /></strong><small>{entry.count} {nouns[entry.count === 1 ? 0 : 1]}
        {entry.durationMs > 0 && ' · ' + formatDuration(0, entry.durationMs)}</small></div>
      <div className="memory-insight-track" aria-hidden="true"><span style={{ width: 100 * entry.count / largest + '%' }} /></div>
    </li>)}</ol>
  </section>;
}

export function MemoryInsights({ day, days, filter, revision }: { day: Date; days: number; filter: MemoryFilter; revision: number }) {
  const [result, setResult] = useState<MemorySummary>();
  const [prior, setPrior] = useState<MemorySummary>();
  const [compare, setCompare] = useState(false);
  const [error, setError] = useState('');
  const [comparisonError, setComparisonError] = useState('');
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let current = true;
    void memoryApi.summary(historyForDay(day, null, days), filter).then(summary => {
      if (current) { setResult(summary); setError(''); }
    }).catch(error => {
      if (current) setError(memoryErrorMessage(error, 'Não foi possível consultar o resumo.'));
    });
    return () => { current = false; };
  }, [day, days, filter, revision, attempt]);

  useEffect(() => {
    if (!compare) return;
    let current = true;
    void memoryApi.summary(historyForDay(localDay(day, -days), null, days), filter).then(summary => {
      if (current) { setPrior(summary); setComparisonError(''); }
    }).catch(error => {
      if (current) setComparisonError(memoryErrorMessage(error, 'Período anterior indisponível.'));
    });
    return () => { current = false; };
  }, [compare, day, days, filter, revision, attempt]);

  if (error) return <section className="memory-insights">
    <p role="alert" className="control-feedback">{error}</p>
    <button type="button" className="ui-button" onClick={() => { setError(''); setAttempt(value => value + 1); }}>Tentar novamente</button>
  </section>;
  if (!result) return <p className="motion-loading" role="status">Consultando o resumo…</p>;
  const metrics = [
    { label: 'Registros', value: result.records, previous: prior?.records },
    { label: 'Sessões', value: result.sessions, previous: prior?.sessions },
    { label: 'Arquivos alterados', value: result.files, previous: prior?.files },
    { label: 'Commits identificados', value: result.commits, previous: prior?.commits },
  ];
  return <section className="memory-insights" aria-label="Estatísticas das fontes autorizadas">
    <header>
      <div><h3>{result.durationMs ? formatDuration(0, result.durationMs) : '0 min'} de uso registrado</h3>
        <p>Com base nas fontes autorizadas para este período.</p></div>
      <button type="button" className="ui-button memory-quiet-action" aria-pressed={compare}
        onClick={() => { setCompare(value => !value); setPrior(undefined); setComparisonError(''); }}>
        <Icon name="timeline" /> {compare ? 'Ocultar comparação' : 'Comparar com o período anterior'}
      </button>
    </header>
    {compare && (!prior && <p role={comparisonError ? 'alert' : 'status'}>{comparisonError || 'Consultando o período anterior…'}</p>)}
    <dl className="memory-insight-counts">
      {metrics.map(metric => <div key={metric.label}><dt>{metric.label}</dt><dd>{metric.value}</dd>
        {compare && prior && <dd className="memory-past-count">Período anterior · {metric.previous}</dd>}
      </div>)}
    </dl>
    {result.records === 0 ? <p role="status">Nenhum registro corresponde a estes filtros e datas.</p>
      : <div className="memory-insight-ranks">
        <Ranking title="Aplicativos utilizados" entries={result.apps} nouns={['sessão', 'sessões']} />
        <Ranking title="Atividades por projeto" entries={result.projects} nouns={['registro', 'registros']} />
      </div>}
    {((result.attentionSources ?? 0) > 0 || (result.dirtyProjects?.length ?? 0) > 0) &&
      <details className="memory-context glass-surface">
        <summary>Situação das fontes agora</summary>
        <div className="memory-context-body">
          {!!result.dirtyProjects?.length && <p>Alterações Git locais identificadas em {result.dirtyProjects.join(', ')}.</p>}
          {!!result.attentionSources && <p>{result.attentionSources} fonte(s) com dados parciais, indisponíveis ou antigos. Confira Fontes e privacidade.</p>}
        </div>
      </details>}
  </section>;
}
