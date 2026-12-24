import { useEffect, useMemo, useRef } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { activityContexts, contextCounts, keepContextIds, type ActivityContext } from './contexts';
import { MemoryRecord } from './MemoryRecord';
import { formatDateTime } from './time';
import type { HistoryRecord } from './types';

const level = {
  confirmed: 'Confirmado por evidências',
  suggested: 'Agrupamento sugerido',
  unassigned: 'Sem contexto identificado',
};

export function MemoryContexts({ records, complete, activeId, targetId, onOpen, onProject, term, inlineDetails }: {
  records: HistoryRecord[]; complete: boolean; activeId?: string; targetId?: string; onOpen: (record: HistoryRecord) => void;
  term?: string; inlineDetails?: boolean; onProject?: (id: string) => void;
}) {
  const shown = useRef<ActivityContext[]>([]);
  const contexts = useMemo(() => keepContextIds(shown.current, activityContexts(records, complete)), [records, complete]);
  useEffect(() => { shown.current = contexts; }, [contexts]);
  const target = useRef<HTMLDetailsElement>(null);
  const targetContext = contexts.find(context => context.entries.some(entry => entry.record.id === targetId))?.id;
  useEffect(() => {
    if (targetContext && target.current) {
      target.current.open = true;
      target.current.scrollIntoView({ block: 'nearest' });
      target.current.querySelector('summary')?.focus({ preventScroll: true });
    }
  }, [targetContext]);

  return <div className="memory-contexts">
    {contexts.map(context => {
      const { apps, files, commits } = contextCounts(context);
      const suggested = context.entries.some(entry => entry.suggested);
      return <details key={context.id} ref={targetContext === context.id ? target : undefined}
        className="memory-context glass-surface" data-steady={context.id}>
        <summary>
          <div className="memory-context-title">
            <strong>{maskedText(context.title)}</strong>
            <span className="memory-evidence" data-confidence={context.confidence}>
              {context.grouping === 'time' ? 'Agrupamento temporal' : level[context.confidence]}
            </span>
          </div>
          <span>{formatDateTime(context.from)}{context.to > context.from && ' – ' + formatDateTime(context.to)}</span>
          <span>{[
            context.entries.length + (context.entries.length === 1 ? ' registro' : ' registros'),
            files ? files + (files === 1 ? ' arquivo com alterações' : ' arquivos com alterações') : '',
            commits ? commits + (commits === 1 ? ' commit identificado' : ' commits identificados') : '',
          ].filter(Boolean).join(' · ')}</span>
        </summary>
        <div className="memory-context-body">
          {context.projectId && onProject && <div className="memory-action-row">
            <button type="button" className="ui-button" onClick={() => onProject(context.projectId!)}>Retomar projeto</button>
          </div>}
          {context.projectId && <p>O contexto reúne registros de arquivos ou Git associados ao projeto no mesmo dispositivo.</p>}
          {suggested && <p>As sessões marcadas como sugeridas estiveram a até oito minutos dessas evidências no mesmo dispositivo, sem outro projeto candidato.</p>}
          {context.grouping === 'time' && <p>Sessões no mesmo dispositivo, separadas por até dois minutos.</p>}
          {apps.length > 0 && <p>Aplicativos {apps.join(', ')}</p>}
          <ol className="memory-record-list" aria-label="Registros originais">
            {context.entries.map(({ record, suggested }) => <li key={record.kind + ':' + record.id}>
              {suggested && <small className="memory-suggested">Associação temporal sugerida</small>}
              <MemoryRecord record={record} onOpen={onOpen} active={record.id === activeId} term={term} inlineDetails={inlineDetails} />
            </li>)}
          </ol>
        </div>
      </details>;
    })}
  </div>;
}
