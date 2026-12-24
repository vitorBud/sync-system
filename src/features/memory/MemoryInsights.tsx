import { useEffect, useId, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { memoryApi, memoryErrorMessage } from './api';
import { formatDuration, historyForDay, localDay } from './time';
import { pendingWork } from './worktreeText';
import type { MemoryFilter, MemoryRank, MemorySummary } from './types';

function Ranking({ title, entries, nouns, action, onOpen }: {
  title: string; entries: MemoryRank[]; nouns: readonly [string, string]; action: string; onOpen: (entry: MemoryRank) => void;
}) {
  const largest = Math.max(1, ...entries.map(entry => entry.count));
  const heading = useId();
  return <section className="memory-insight-rank" aria-labelledby={heading}>
    <h3 id={heading}>{title}</h3>
    {!entries.length && <p>Sem registros deste tipo no período.</p>}
    <ol>{entries.map(entry => <li key={entry.projectId ?? entry.name}>
      <div><button type="button" className="memory-insight-link" onClick={() => onOpen(entry)}>
        <strong>{maskedText(entry.name)}</strong><span>{action} <Icon name="chevron" /></span></button><small>{entry.count} {nouns[entry.count === 1 ? 0 : 1]}
        {entry.durationMs > 0 && ' · ' + formatDuration(0, entry.durationMs)}</small></div>
      <div className="memory-insight-track" aria-hidden="true"><span style={{ width: 100 * entry.count / largest + '%' }} /></div>
    </li>)}</ol>
  </section>;
}

export function MemoryInsights({ day, days, filter, revision, onProject, onApp, onSources }: {
  day: Date; days: number; filter: MemoryFilter; revision: number;
  onProject: (id: string) => void; onApp: (name: string) => void; onSources: () => void;
}) {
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

  // Uma atualização que falha não tira da tela o resumo que já estava aberto.
  const failure = error && <div className="memory-action-row">
    <p role="alert" className="control-feedback">{error}</p>
    <button type="button" className="ui-button" onClick={() => { setError(''); setAttempt(value => value + 1); }}>Tentar novamente</button>
  </div>;
  if (!result && failure) return <section className="memory-insights">{failure}</section>;
  if (!result) return <p className="motion-loading" role="status">Consultando o resumo…</p>;
  const attention = result.attentionSources ?? 0;
  const pending = result.pendingProjects ?? [];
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
    {failure}
    {(attention > 0 || pending.length > 0) && <section aria-labelledby="memory-next-title">
      <h3 id="memory-next-title">Para continuar</h3>
      <ul className="memory-insight-next">
        {pending.map(project => <li key={project.projectId}><button type="button" className="memory-resume-row memory-resume-activity"
          onClick={() => onProject(project.projectId)}>
          <span className="memory-resume-icon"><Icon name="branch" /></span>
          <span className="memory-resume-copy"><strong>{maskedText(project.name)}</strong>
            <small>{pendingWork(project.worktree)}{project.worktree.incomplete && ' · Leitura parcial'}</small></span>
          <span className="memory-resume-arrow"><Icon name="chevron" /></span>
        </button></li>)}
        {attention > 0 && <li><button type="button" className="memory-resume-row memory-resume-activity" onClick={onSources}>
          <span className="memory-resume-icon"><Icon name="shield" /></span>
          <span className="memory-resume-copy"><strong>Revisar fontes</strong>
            <small>{attention === 1 ? '1 fonte com dados parciais, indisponíveis ou antigos'
              : `${attention} fontes com dados parciais, indisponíveis ou antigos`}</small></span>
          <span className="memory-resume-arrow"><Icon name="chevron" /></span>
        </button></li>}
      </ul>
    </section>}
    {compare && (!prior && <p role={comparisonError ? 'alert' : 'status'}>{comparisonError || 'Consultando o período anterior…'}</p>)}
    <dl className="memory-insight-counts">
      {metrics.map(metric => <div key={metric.label}><dt>{metric.label}</dt><dd>{metric.value}</dd>
        {compare && prior && <dd className="memory-past-count">Período anterior · {metric.previous}</dd>}
      </div>)}
    </dl>
    {result.records === 0 ? <p role="status">Nenhum registro corresponde a estes filtros e datas.</p>
      : <div className="memory-insight-ranks">
        <Ranking title="Aplicativos utilizados" entries={result.apps} nouns={['sessão', 'sessões']} action="Ver sessões" onOpen={entry => onApp(entry.name)} />
        <Ranking title="Atividades por projeto" entries={result.projects} nouns={['registro', 'registros']} action="Retomar" onOpen={entry => { if (entry.projectId) onProject(entry.projectId); }} />
      </div>}
  </section>;
}
