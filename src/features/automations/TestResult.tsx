import { PrivateText } from '../../design-system/privacy/PrivateText';
import type { Preview } from './api';
import { describeCondition, describeTask, type Draft, type Sources } from './rules';

const holds = (value: boolean | null) => value === null ? 'Não deu para conferir' : value ? 'Vale agora' : 'Não vale agora';

function verdict(draft: Draft, preview: Preview) {
  if (!draft.conditions.length || draft.trigger.type === 'manual') return 'Sem condições a conferir: a regra rodaria.';
  if (preview.wouldRun === null) return 'Uma condição não pôde ser conferida. Sem essa certeza, a regra não roda.';
  return preview.wouldRun ? 'As condições valem agora: a regra rodaria.' : 'As condições não valem agora: a regra não rodaria.';
}

export function TestResult({ draft, preview, sources }: { draft: Draft; preview: Preview; sources: Sources }) {
  return <section className="test-result motion-enter" role="status" aria-label="Resultado do teste">
    <h3>Teste: nada foi executado</h3>
    <p>{verdict(draft, preview)}</p>
    <ul role="list">
      {draft.conditions.flatMap((group, groupIndex) => group.map((condition, index) => {
        const value = preview.conditions[groupIndex]?.[index] ?? null;
        return <li key={`${groupIndex}-${index}`} data-tone={value ? 'good' : 'neutral'}>
          <span><PrivateText value={describeCondition(condition, sources)} /></span><small>{holds(value)}</small></li>;
      }))}
      {draft.steps.map((step, index) => {
        const { problem, sensitive } = preview.steps[index] ?? { problem: null, sensitive: false };
        return <li key={index} data-tone={problem ? 'bad' : 'good'}>
          <span>{index + 1}. <PrivateText value={describeTask(step.task, sources)} /></span>
          <small>{problem ? <>Não daria certo agora. <PrivateText value={problem} /></> : 'Nada impede agora.'}
            {sensitive && ' Pede sua autorização.'}</small></li>;
      })}
    </ul>
  </section>;
}
