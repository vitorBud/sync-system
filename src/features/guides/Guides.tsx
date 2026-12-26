import { Fragment, useLayoutEffect, useRef, useState } from 'react';
import type { PanelView } from '../../components/layout/navigation';
import { invoke } from '../../platform/invoke.ts';
import { native } from '../../platform/window';
import { guides } from './content';
import { guideTopics, type GuideTopic } from './topics';

export function Guides({ initialTopic = 'start', onNavigate, onOpenSetup }: {
  initialTopic?: GuideTopic;
  onNavigate: (view: PanelView) => void;
  onOpenSetup: () => void;
}) {
  const [selected, setSelected] = useState<GuideTopic>(initialTopic);
  const [linkError, setLinkError] = useState('');
  const topic = guideTopics.find(item => item.id === selected) ?? guideTopics[0];
  const guide = guides[topic.id];
  const header = useRef<HTMLElement>(null);
  const shown = useRef(selected);

  // Um assunto do fim da lista abre com o começo do tutorial à vista.
  useLayoutEffect(() => {
    if (shown.current === selected) return;
    shown.current = selected;
    header.current?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  return <div className="module">
    <header className="module-header"><h1>Tutoriais</h1></header>
    <div className="guides-layout">
      <nav className="guides-topics" aria-label="Assuntos dos tutoriais">
        {guideTopics.map((item, index) => <Fragment key={item.id}>
          {item.group !== guideTopics[index - 1]?.group && <h2 className="guides-group">{item.group}</h2>}
          <button type="button" className="guide-topic-btn" aria-current={item.id === topic.id ? 'true' : undefined}
            onClick={() => { setSelected(item.id); setLinkError(''); }}>{item.title}</button>
        </Fragment>)}
      </nav>

      <article className="guide-content motion-enter" key={topic.id} aria-labelledby="guide-title">
        <header className="guide-header" ref={header}>
          <div>
            <h2 id="guide-title">{topic.title}</h2>
            <p>{guide.subtitle}</p>
          </div>
          <div className="guide-header-actions">
            {topic.id === 'remote' && native && <button type="button" className="ui-button" onClick={() => {
              setLinkError('');
              void invoke('open_rustdesk_guide').catch(error => setLinkError(String(error)));
            }}>Site do RustDesk ↗</button>}
            <button type="button" className="ui-button ui-button-primary"
              onClick={() => guide.target === 'setup' ? onOpenSetup() : onNavigate(guide.target)}>{guide.action}</button>
          </div>
        </header>

        {linkError && <p className="control-feedback" role="alert">{linkError}</p>}
        <section className="guide-requirements">
          <h3>O que você precisa</h3>
          <ul className="guide-req-list">{guide.needs.map(need => <li key={need}>{need}</li>)}</ul>
        </section>
        <ol className="guide-steps">
          {guide.steps.map(step => <li key={step.title}><h3>{step.title}</h3><p>{step.detail}</p></li>)}
        </ol>
        <aside className="guide-tip" aria-label="Dica"><strong>Dica:</strong> {guide.tip}</aside>
      </article>
    </div>
  </div>;
}
