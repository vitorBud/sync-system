import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { native } from '../../platform/window';
import { formatDateTime } from '../memory/time';
import { AnswerText, Proposal, SourceRow, ToolStep, type Cited, type Places } from './Answer';
import { assistantApi, type Problem, type Source, type Status } from './api';
import { AssistantSetup } from './AssistantSetup';
import { citedSources } from './markdown';
import { needsEmergency, problems, runningText, tokensText, usedTokens, type ProblemAction } from './text';
import { groupTurns, sourcesByName, type Turn } from './turns';
import { useAssistant, type LiveNow } from './useAssistant';
import './assistant.css';

const examples = [
  'Onde está o arquivo que baixei ontem?',
  'Quais projetos têm alterações não commitadas?',
  'O que eu fazia no outro computador antes de sair?',
];

const actionLabels: Record<ProblemAction, string> = {
  retry: 'Tentar de novo', settings: 'Abrir IA do Assistente', usage: 'Gerenciar uso', new: 'Nova conversa', raise: 'Liberar mais uma cota',
};

function ProblemNote({ problem, external, onAction, onEmergency }: {
  problem: Problem; external: boolean; onAction: (action: ProblemAction) => void; onEmergency?: () => void;
}) {
  const { text, action } = problems[problem];
  return <div className="assistant-problem" role="status">
    <Icon name="info" /><p>{problem === 'network' && !external ? 'O modelo deste computador parou de responder. Tente de novo.' : text}</p>
    <div>
      {action && <button type="button" className="ui-button" onClick={() => onAction(action)}>{actionLabels[action]}</button>}
      {onEmergency && <button type="button" className="ui-button" onClick={onEmergency}>Perguntar à IA de emergência</button>}
    </div>
  </div>;
}

function TurnView({ turn, sources, live, external, places, onDecide, children }: {
  turn: Turn; sources: Map<string, Source>; live: LiveNow | null; external: boolean; places: Places;
  onDecide: (id: string, approved: boolean) => Promise<void>; children?: React.ReactNode;
}) {
  const prefix = useId();
  const details = useRef<HTMLDetailsElement>(null);
  const texts = turn.parts.flatMap(part => part.type === 'text' ? [part.text] : []);
  const names = citedSources(live?.text ? [...texts, live.text] : texts).filter(name => sources.has(name));
  const cited: Cited = {
    number: name => names.includes(name) ? names.indexOf(name) + 1 : null,
    title: name => maskedText(sources.get(name)?.title ?? ''),
    open: name => {
      if (!details.current) return;
      details.current.open = true;
      details.current.querySelector<HTMLElement>(`#assistant-source-${name}`)?.focus();
    },
  };
  return <article className="assistant-turn" aria-labelledby={prefix}>
    <div className="assistant-question"><p id={prefix}><PrivateText value={turn.question} /></p>
      <time dateTime={new Date(turn.atUtcMs).toISOString()}>{formatDateTime(turn.atUtcMs)}</time></div>
    <div className="assistant-answer">
      {turn.parts.map(part => part.type === 'text' ? <AnswerText key={'t' + part.id} text={part.text} cited={cited} />
        : <ToolStep key={part.id} result={part.result} external={external} />)}
      {live?.text && <AnswerText text={live.text} cited={cited} />}
      {live?.proposal ? <Proposal key={live.proposal.id} live={live} onDecide={onDecide} />
        : live && <p className="motion-loading assistant-working" role="status">{live.tool ? runningText(live.tool) : live.text ? 'Escrevendo…' : 'Pensando…'}</p>}
      {names.length > 0 && <details className="assistant-sources" ref={details}>
        <summary>{names.length === 1 ? '1 fonte' : `${names.length} fontes`}</summary>
        <ol>{names.map((name, index) => <SourceRow key={name} source={sources.get(name)!} number={index + 1} places={places} />)}</ol>
      </details>}
      {children}
    </div>
  </article>;
}

function Composer({ blocked, live, status, conversation, onSend, onStop, onSetup, onUsage }: {
  blocked: boolean; live: LiveNow | null; status: Status; conversation: ReturnType<typeof useAssistant>['opened'];
  onSend: (text: string) => Promise<boolean>; onStop: () => void; onSetup: () => void; onUsage: () => void;
}) {
  const [text, setText] = useState('');
  const [sending, setSending] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);
  const local = conversation?.conversation.provider === 'ollama';
  const model = conversation?.conversation.model ?? status.chatgpt.model;

  useLayoutEffect(() => {
    if (!field.current) return;
    field.current.style.height = 'auto';
    field.current.style.height = `${Math.min(field.current.scrollHeight, 132)}px`;
  }, [text]);

  async function submit() {
    if (!text.trim() || live || sending || blocked) return;
    setSending(true);
    if (await onSend(text)) setText('');
    setSending(false);
  }

  const spent = conversation && usedTokens(conversation.conversation.usage);
  return <form className="assistant-composer glass-surface" onSubmit={event => { event.preventDefault(); void submit(); }}>
    <textarea ref={field} rows={1} aria-label="Pergunta" placeholder="Pergunte sobre arquivos, projetos e computadores…" maxLength={16_000}
      value={text} disabled={blocked} onChange={event => setText(event.target.value)}
      onKeyDown={event => {
        if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
        event.preventDefault();
        void submit();
      }} />
    {live ? <button type="button" className="ui-button" onClick={onStop}>Parar</button>
      : <button type="submit" className="ui-button ui-button-primary" disabled={blocked || sending || !text.trim()}>Enviar</button>}
    <p className="assistant-using">
      <span>{local ? 'IA de emergência, neste computador' : 'Usando o plano do ChatGPT'}</span>
      {model && <button type="button" className="text-link" title="IA do Assistente" onClick={onSetup}>{model}</button>}
      {!!spent && <span>{tokensText(spent)}{local ? '' : ` de ${tokensText(conversation.conversation.tokenLimit)}`} tokens</span>}
      {!local && <button type="button" className="text-link" onClick={onUsage}>Gerenciar uso</button>}
    </p>
  </form>;
}

function RenameDialog({ title, onSave, onClose }: { title: string; onSave: (name: string) => Promise<void>; onClose: () => void }) {
  const [name, setName] = useState(title);
  const [busy, setBusy] = useState(false);
  return <Dialog title="Renomear conversa" busy={busy} onCancel={onClose}>{close => <form onSubmit={event => {
    event.preventDefault();
    setBusy(true);
    void onSave(name).then(() => close()).finally(() => setBusy(false));
  }}>
    <label className="assistant-field">Nome<input className="search-input" autoFocus maxLength={60} value={name} onChange={event => setName(event.target.value)} /></label>
    <div className="sync-dialog-actions"><DialogDismiss className="ui-button">Cancelar</DialogDismiss>
      <button type="submit" className="ui-button ui-button-primary" disabled={busy || !name.trim()}>Salvar</button></div>
  </form>}</Dialog>;
}

export function Assistant(places: Places) {
  const state = useAssistant();
  const { status, conversations, opened, selected, select, live, fail } = state;
  const [dialog, setDialog] = useState<'setup' | 'rename' | 'delete' | 'clear' | null>(null);
  const [blocked, setBlocked] = useState<Problem | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const [setupRound, setSetupRound] = useState(0);

  const turns = useMemo(() => groupTurns(opened?.messages ?? []), [opened]);
  const sources = useMemo(() => sourcesByName(opened?.messages ?? []), [opened]);
  const liveHere = live && live.conversation === selected ? live : null;
  const external = opened?.conversation.provider !== 'ollama';
  const ready = !!status?.chatgpt.signedIn && !!status.chatgpt.consent && !!status.chatgpt.model;
  const consent = status?.chatgpt.consent?.join();

  // Só depois da resposta: durante ela, o próprio motor confere a autorização a cada passo.
  const answering = !!liveHere;
  useEffect(() => {
    setBlocked(null);
    if (!native || !selected || answering) return;
    let active = true;
    assistantApi.blocked(selected).then(problem => { if (active) setBlocked(problem); }).catch(() => {});
    return () => { active = false; };
  }, [selected, consent, answering]);

  // Acompanha a escrita só enquanto a pessoa estiver no fim da conversa.
  useLayoutEffect(() => {
    if (follow.current && scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight;
  }, [turns, live]);
  useLayoutEffect(() => { follow.current = true; }, [selected]);

  async function send(text: string, emergency = false) {
    follow.current = true;
    state.setError('');
    try {
      const id = await assistantApi.send(emergency ? null : selected, text, emergency);
      select(id);
      await Promise.all([state.refresh(), state.read(), state.list()]);
      return true;
    } catch (cause) { fail(cause); return false; }
  }

  const attempt = (operation: () => Promise<unknown>) => { state.setError(''); void operation().catch(fail); };
  const usage = () => attempt(assistantApi.openUsage);

  function act(action: ProblemAction) {
    if (action === 'settings') setDialog('setup');
    else if (action === 'usage') usage();
    else if (action === 'new') select(null);
    else if (selected) attempt(async () => {
      if (action === 'raise') await assistantApi.raiseLimit(selected);
      follow.current = true;
      await assistantApi.retry(selected);
      await Promise.all([state.refresh(), state.read()]);
    });
  }

  const askEmergency = (question: string) => status?.emergency ? void send(question, true) : setDialog('setup');

  if (!native) return <div className="module assistant-unavailable"><p>O Assistente funciona no aplicativo instalado.</p></div>;
  if (!status) return <div className="module assistant-unavailable">{state.error
    ? <p className="control-feedback" role="alert">{state.error}</p> : <p className="motion-loading" role="status">Abrindo o Assistente…</p>}</div>;

  const last = turns.at(-1);
  // Uma resposta que ficou aberta sem ninguém respondendo foi interrompida, como ao fechar o SYNC.
  const problem = last && !liveHere ? last.problem ?? (last.open ? 'cancelled' : null) : null;
  const canAsk = selected ? !!opened && !blocked && !(external && !ready) : ready;
  const showProblem = problem ?? (selected && !liveHere ? blocked : null);

  return <div className="assistant">
    <aside className="assistant-list" aria-label="Conversas">
      <button type="button" className="ui-button assistant-new" aria-current={!selected || undefined} onClick={() => select(null)}><Icon name="add" />Nova conversa</button>
      <input className="search-input" type="search" aria-label="Buscar nas conversas" placeholder="Buscar nas conversas"
        value={state.term} onChange={event => state.setTerm(event.target.value)} />
      <ul>{conversations?.map(item => <li key={item.id}><button type="button" aria-current={item.id === selected || undefined} onClick={() => select(item.id)}>
        <span>{maskedText(item.title)}</span>
        <small>{live?.conversation === item.id ? 'Respondendo…' : formatDateTime(item.updatedAtUtcMs)}{item.provider === 'ollama' ? ' · emergência' : ''}</small>
      </button></li>)}</ul>
      {conversations && !conversations.length && <p>{state.term ? 'Nenhuma conversa encontrada.' : 'As conversas ficam só neste computador.'}</p>}
      <div className="assistant-list-footer">
        <button type="button" className="text-link" onClick={() => setDialog('setup')}>IA do Assistente</button>
        {!!conversations?.length && !state.term && <button type="button" className="text-link" onClick={() => setDialog('clear')}>Apagar tudo</button>}
      </div>
    </aside>

    <section className="assistant-chat" aria-label="Conversa">
      {opened && <header className="assistant-chat-header"><h1><PrivateText value={opened.conversation.title} /></h1>
        <button type="button" className="icon-button" aria-label="Renomear conversa" title="Renomear" onClick={() => setDialog('rename')}><Icon name="edit" /></button>
        <button type="button" className="icon-button" aria-label="Apagar conversa" title="Apagar" onClick={() => setDialog('delete')}><Icon name="remove" /></button>
      </header>}
      <div className="assistant-scroll" ref={scroller} onScroll={event => {
        const box = event.currentTarget;
        follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 48;
      }}>
        {!selected && <div className="assistant-welcome">
          <h1>Pergunte ao SYNC</h1>
          {ready ? <>
            <p>O Assistente consulta os seus computadores, arquivos e projetos e mostra de onde veio cada dado. Ele só age depois da sua confirmação.</p>
            <ul>{examples.map(example => <li key={example}><button type="button" className="ui-button" disabled={!!live} onClick={() => void send(example)}>{example}</button></li>)}</ul>
          </> : <>
            <p>{!status.chatgpt.signedIn ? 'Use a sua conta do ChatGPT aqui dentro, com o contexto do SYNC. O uso conta no seu plano, e você escolhe quais dados ele pode receber.'
              : !status.chatgpt.consent ? 'Conta conectada. Falta escolher o que o ChatGPT pode receber do SYNC.' : 'Conta conectada. Falta escolher um modelo.'}</p>
            <div className="assistant-row">
              <button type="button" className="ui-button ui-button-primary" onClick={() => setDialog('setup')}>{status.chatgpt.signedIn ? 'Continuar' : 'Conectar o ChatGPT'}</button>
            </div>
          </>}
        </div>}
        {selected && !opened && !state.error && <p className="motion-loading" role="status">Abrindo a conversa…</p>}
        {turns.map(turn => <TurnView key={turn.id} turn={turn} sources={sources} live={turn === last ? liveHere : null}
          external={external} places={places} onDecide={async (id, approved) => { await assistantApi.decide(id, approved).catch(fail); }}>
          {turn === last && showProblem && <ProblemNote problem={showProblem} external={external} onAction={act}
            onEmergency={external && needsEmergency(showProblem) && !live ? () => askEmergency(turn.question) : undefined} />}
        </TurnView>)}
      </div>
      {state.error && <p className="control-feedback" role="alert">{state.error}</p>}
      {(selected || ready) && <Composer key={selected ?? 'new'} blocked={!canAsk} live={liveHere} status={status} conversation={opened}
        onSend={text => send(text)} onStop={() => attempt(assistantApi.cancel)} onSetup={() => setDialog('setup')} onUsage={usage} />}
    </section>

    {dialog === 'setup' && <AssistantSetup key={setupRound} status={status} onStatus={state.setStatus}
      onClose={() => { setDialog(null); setSetupRound(value => value + 1); attempt(state.refresh); }} />}
    {dialog === 'rename' && opened && <RenameDialog title={opened.conversation.title} onClose={() => setDialog(null)}
      onSave={async name => {
        try { await assistantApi.rename(opened.conversation.id, name); await Promise.all([state.read(), state.list()]); }
        catch (cause) { fail(cause); }
      }} />}
    {(dialog === 'delete' && opened || dialog === 'clear') && <Dialog title={dialog === 'clear' ? 'Apagar todas as conversas?' : 'Apagar esta conversa?'}
      description="As mensagens saem deste computador e não podem ser recuperadas. O que já foi enviado ao ChatGPT não é afetado." onCancel={() => setDialog(null)}>
      {close => <div className="sync-dialog-actions"><DialogDismiss className="ui-button">Cancelar</DialogDismiss>
        <button type="button" className="ui-button ui-button-danger" onClick={() => {
          const id = dialog === 'clear' ? null : selected;
          close(() => { setDialog(null); attempt(async () => { await assistantApi.remove(id); select(null); await state.list(); }); });
        }}>Apagar</button></div>}
    </Dialog>}
  </div>;
}
