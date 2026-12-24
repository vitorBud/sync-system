import { Fragment, useEffect, useState, type ReactNode } from 'react';
import { Icon, type IconName } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import type { DeviceEntry } from '../controls/Controls';
import type { PanelView } from '../../components/layout/navigation';
import { memoryApi, memoryErrorMessage } from '../memory/api';
import { formatDateTime } from '../memory/time';
import type { Card, Source, ToolResult } from './api';
import { parseMarkdown, type Block, type Inline } from './markdown';
import { countdown, decisionText, doneText, originText, readable } from './text';
import type { LiveNow } from './useAssistant';

export type Places = { onNavigate: (view: PanelView) => void; onOpenDevices: (entry?: DeviceEntry) => void };

/** Número de cada fonte nesta resposta e o caminho até a linha dela. */
export type Cited = { number: (name: string) => number | null; title: (name: string) => string; open: (name: string) => void };

function Text({ parts, cited }: { parts: Inline[]; cited: Cited }) {
  return <>{parts.map((part, index) => {
    if (part.type === 'source') {
      const number = cited.number(part.name);
      // Um nome que o SYNC não forneceu não vira fonte.
      return number === null ? null : <button key={index} type="button" className="assistant-cite"
        aria-label={`Fonte ${number}: ${cited.title(part.name)}`} onClick={() => cited.open(part.name)}>{number}</button>;
    }
    if (part.type === 'code') return <code key={index}><PrivateText value={part.text} /></code>;
    if (part.type === 'strong') return <strong key={index}><PrivateText value={part.text} /></strong>;
    if (part.type === 'em') return <em key={index}><PrivateText value={part.text} /></em>;
    return <PrivateText key={index} value={part.text} />;
  })}</>;
}

function Piece({ block, cited }: { block: Block; cited: Cited }): ReactNode {
  const text = (parts: Inline[]) => <Text parts={parts} cited={cited} />;
  switch (block.type) {
    case 'heading': return <p className="assistant-heading">{text(block.content)}</p>;
    case 'paragraph': return <p>{text(block.content)}</p>;
    case 'quote': return <blockquote>{text(block.content)}</blockquote>;
    case 'rule': return <hr />;
    case 'code': return <pre><code><PrivateText value={block.text} /></code></pre>;
    case 'list': {
      const items = block.items.map((item, index) => <li key={index}>{text(item)}</li>);
      return block.ordered ? <ol start={block.start}>{items}</ol> : <ul>{items}</ul>;
    }
    case 'table': return <div className="assistant-table"><table>
      <thead><tr>{block.head.map((cell, index) => <th key={index} scope="col">{text(cell)}</th>)}</tr></thead>
      <tbody>{block.rows.map((row, index) => <tr key={index}>{row.map((cell, at) => <td key={at}>{text(cell)}</td>)}</tr>)}</tbody>
    </table></div>;
  }
}

export function AnswerText({ text, cited }: { text: string; cited: Cited }) {
  return <div className="assistant-text">{parseMarkdown(text).map((block, index) =>
    <Fragment key={index}><Piece block={block} cited={cited} /></Fragment>)}</div>;
}

const icons: Record<Source['target']['kind'], IconName> = {
  device: 'devices', indexedFile: 'file', recordedFile: 'file', sharedFile: 'file', project: 'code', game: 'games', item: 'timeline',
};

export function SourceRow({ source, number, places }: { source: Source; number: number; places: Places }) {
  const [state, setState] = useState<{ busy: boolean; error?: string }>({ busy: false });
  const { target } = source;
  async function run(operation: () => Promise<void>) {
    setState({ busy: true });
    try { await operation(); setState({ busy: false }); }
    catch (cause) { setState({ busy: false, error: memoryErrorMessage(cause, 'Não foi possível abrir. O item pode ter sido movido ou removido.') }); }
  }
  const shortcut: [string, () => void] | null =
    target.kind === 'indexedFile' ? ['Mostrar na pasta', () => void run(() => memoryApi.revealIndexedFile(target.id))]
    : target.kind === 'recordedFile' ? ['Mostrar na pasta', () => void run(() => memoryApi.revealFile(target.id))]
    : target.kind === 'project' && !target.owner ? ['Abrir pasta', () => void run(() => memoryApi.openProject(target.id, 'openFolder'))]
    : target.kind === 'game' ? ['Ver na Biblioteca', () => places.onNavigate('games')]
    : target.kind === 'device' ? ['Ver em Dispositivos', () => places.onOpenDevices(target.registered
      ? { type: 'select', id: target.registered } : target.fingerprint ? { type: 'connect' } : { type: 'select', id: 'local' })]
    : null;
  const announcedDevice = target.kind === 'device' && !target.registered && !!target.fingerprint;
  return <li className="assistant-source" id={`assistant-source-${source.name}`} tabIndex={-1}>
    <span className="assistant-source-number" aria-hidden="true">{number}</span>
    <Icon name={icons[target.kind]} />
    <div>
      <strong>{announcedDevice ? <SensitiveValue kind="name" label="Nome anunciado pelo computador" value={source.title} />
        : <PrivateText value={source.title} />}</strong>
      <small>{target.kind !== 'device' && <>{source.computer === null ? 'Este computador'
        : source.announced ? <SensitiveValue kind="name" label="Nome anunciado pelo computador" value={source.computer} />
        : <PrivateText value={source.computer} />}{' · '}</>}{originText(source, formatDateTime)}</small>
      {state.error && <p className="control-feedback" role="alert">{state.error}</p>}
    </div>
    {shortcut && <button type="button" className="text-link" disabled={state.busy} onClick={shortcut[1]}>{shortcut[0]}</button>}
  </li>;
}

function CardText({ card }: { card: Card }) {
  return <>
    <strong className="assistant-card-title">{card.title}</strong>
    <p><PrivateText value={card.target} /></p>
    <p>{card.effect}</p>
    {card.details.length > 0 && <ul>{card.details.map(detail => <li key={detail}><PrivateText value={detail} /></li>)}</ul>}
  </>;
}

export function ToolStep({ result, external }: { result: ToolResult; external: boolean }) {
  return <>
    {result.decided && <div className="assistant-card" data-failed={result.decided.failed || undefined}>
      <CardText card={result.decided.card} />
      <p className="assistant-card-result" role="status">{decisionText(result.decided)}</p>
    </div>}
    <details className="assistant-step">
      <summary><Icon name={result.error && !result.decided ? 'info' : 'search'} />{doneText(result)}</summary>
      <p>{external ? 'Texto enviado ao ChatGPT:' : 'Texto entregue ao modelo deste computador:'}</p>
      <pre><PrivateText value={readable(result.content)} /></pre>
    </details>
  </>;
}

/** O gesto que aprova a ação exata do cartão. O modelo não alcança estes botões. */
export function Proposal({ live, onDecide }: { live: LiveNow; onDecide: (id: string, approved: boolean) => Promise<void> }) {
  const proposal = live.proposal!;
  const [left, setLeft] = useState(proposal.expiresInMs);
  const [total] = useState(proposal.expiresInMs);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const update = () => setLeft(Math.max(0, proposal.expiresInMs - (performance.now() - live.receivedAt)));
    update();
    const timer = window.setInterval(update, 1000);
    return () => window.clearInterval(timer);
  }, [proposal.expiresInMs, live.receivedAt]);
  async function decide(approved: boolean) {
    setBusy(true);
    try { await onDecide(proposal.id, approved); } finally { setBusy(false); }
  }
  return <section className="assistant-card motion-enter" data-waiting aria-label="Pedido de confirmação">
    <span className="assistant-card-label">O Assistente propõe. Nada acontece sem a sua confirmação.</span>
    <CardText card={proposal.card} />
    <div className="assistant-countdown"><span aria-hidden="true"><i style={{ transform: `scaleX(${left / total})` }} /></span>
      <small>Vale por {countdown(left)}</small></div>
    <div className="assistant-card-actions">
      <button type="button" className="ui-button" disabled={busy} onClick={() => void decide(false)}>Recusar</button>
      <button type="button" className="ui-button ui-button-primary" disabled={busy || left <= 0} onClick={() => void decide(true)}>Confirmar</button>
    </div>
  </section>;
}
