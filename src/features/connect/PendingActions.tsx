import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { Icon, type IconName } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { native } from '../../platform/window';
import { automationError, automationsApi, type Question } from '../automations/api';
import { useAutomationQuestions } from '../automations/useQuestions';
import { remoteApi, remoteError } from '../remote/api';
import { askedText } from '../remote/text';
import { useRemote } from '../remote/useRemote';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { connectApi, connectError } from './api';
import { transferSize } from './transferText';
import { useConnect } from './useConnect';
import {
  formatCountdown, newArrivals, pendingActions, secondsLeft, TRANSFER_WAIT_MS, type PendingAction,
} from './pending';

async function requestAttention() {
  if (!native || document.hasFocus()) return;
  try {
    const { getCurrentWindow, UserAttentionType } = await import('@tauri-apps/api/window');
    await getCurrentWindow().requestUserAttention(UserAttentionType.Informational);
  } catch { /* A atenção da janela é um reforço; o aviso continua na interface. */ }
}

function Card({ icon, title, children, actions, expiresAtUtcMs, waitMs = TRANSFER_WAIT_MS, now, tone }: {
  icon: IconName; title: string; children: ReactNode; actions: ReactNode;
  expiresAtUtcMs: number | null; waitMs?: number; now: number; tone?: 'waiting';
}) {
  const seconds = secondsLeft(expiresAtUtcMs, now);
  const urgent = seconds !== null && seconds <= 15;
  const style = seconds === null ? undefined
    : { '--pending-remaining': Math.min(1, (seconds * 1000) / waitMs) } as CSSProperties;
  return <li className="pending-card" data-tone={tone} data-urgent={urgent || undefined} style={style}>
    <span className="pending-icon" aria-hidden="true"><Icon name={icon} /></span>
    <div className="pending-body">
      <div className="pending-title">
        <strong>{title}</strong>
        {seconds !== null && <small className="pending-time" aria-label={seconds > 0
          ? `${tone === 'waiting' ? 'Prazo para aceitar no outro computador' : 'Prazo para responder'}: ${seconds} segundos`
          : 'Prazo encerrado'}>{seconds > 0 ? formatCountdown(seconds) : 'Encerrado'}</small>}
      </div>
      <p>{children}</p>
      {seconds !== null && <span className="pending-countdown-track" aria-hidden="true"><span /></span>}
      <div className="pending-actions">{actions}</div>
    </div>
  </li>;
}

export function PendingActions({ onReview, compact }: {
  onReview: () => void;
  /** Na tela de Dispositivos o painel do Connect já mostra as pendências; aqui fica só um atalho. */
  compact?: boolean;
}) {
  const { status, refresh } = useConnect();
  const actions = pendingActions(status);
  const questions = useAutomationQuestions();
  const { overview: access, accept } = useRemote();
  const request = access?.request;
  const { remote } = useRemoteComputers();
  // O nome que a pessoa deu ao computador ajuda a decidir. O anunciado por ele fica protegido.
  const asker = request && remote?.settings.computers.find(item => item.connectFingerprint === request.fingerprint)?.name;
  const [now, setNow] = useState(() => Date.now());
  const [busy, setBusy] = useState<string>();
  const [feedback, setFeedback] = useState('');
  const seen = useRef(new Set<string>());
  const asked = useRef(new Set<string>());
  const timed = actions.length + questions.length > 0 || !!request;

  useEffect(() => {
    if (!timed) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [timed]);

  const keys = actions.map(action => action.kind + ':' + action.id).join('|');
  useEffect(() => {
    const arrived = newArrivals(actions, seen.current);
    seen.current = new Set(actions.map(action => action.kind + ':' + action.id));
    if (arrived.length) void requestAttention();
    // `keys` resume a lista; reagir a cada objeto novo repetiria a atenção a cada consulta.
  }, [keys]);

  useEffect(() => {
    if (questions.some(question => !asked.current.has(question.id))) void requestAttention();
    asked.current = new Set(questions.map(question => question.id));
  }, [questions]);

  useEffect(() => { if (request) void requestAttention(); }, [request?.id]);

  useEffect(() => {
    if (!feedback) return;
    const timer = window.setTimeout(() => setFeedback(''), 12_000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  if (!native || (!actions.length && !questions.length && !feedback && !request)) return null;

  async function answer(id: string, accept: boolean) {
    setBusy(id);
    setFeedback('');
    try { await automationsApi.answer(id, accept); }
    catch (cause) { setFeedback(automationError(cause)); }
    finally { setBusy(undefined); }
  }

  async function decide(id: string, choice: 'refuse' | 'view' | 'accept') {
    setBusy(id);
    setFeedback('');
    try { accept(await remoteApi.decide(id, choice)); }
    catch (cause) { setFeedback(remoteError(cause)); }
    finally { setBusy(undefined); }
  }

  const ask = (question: Question) => <Card key={question.id} icon="automations" title="Uma automação pergunta"
    expiresAtUtcMs={question.expiresAtUtcMs} waitMs={question.seconds * 1000} now={now}
    actions={<>
      <button type="button" className="ui-button" disabled={busy !== undefined} onClick={() => void answer(question.id, false)}>Não</button>
      <button type="button" className="ui-button ui-button-primary" disabled={busy !== undefined} onClick={() => void answer(question.id, true)}>Sim, continuar</button>
    </>}>
    <b><PrivateText value={question.name} /></b>. <PrivateText value={question.text} />
    {question.file && <> Arquivo: <b><PrivateText value={question.file} /></b></>}
  </Card>;

  async function perform(id: string, operation: () => Promise<boolean | void>, failure?: string) {
    setBusy(id);
    setFeedback('');
    try {
      const result = await operation();
      if (result === false && failure) setFeedback(failure);
    } catch (cause) { setFeedback(connectError(cause)); }
    finally { refresh(); setBusy(undefined); }
  }

  const peer = (name: string) => <SensitiveValue kind="name" label="Outro computador" value={name} />;
  const card = (action: PendingAction) => {
    const disabled = busy !== undefined;
    switch (action.kind) {
      case 'incoming': {
        const { transfer } = action;
        return <Card key={action.id} icon="updates" title={transfer.items > 1 ? 'Itens chegando' : 'Arquivo chegando'}
          expiresAtUtcMs={action.expiresAtUtcMs} now={now}
          actions={<>
            <button type="button" className="ui-button" disabled={disabled}
              onClick={() => void perform(action.id, () => connectApi.respondTransfer(transfer.id, false))}>Recusar</button>
            <button type="button" className="ui-button ui-button-primary" disabled={disabled}
              onClick={() => void perform(action.id, () => connectApi.respondTransfer(transfer.id, true))}>
              {busy === action.id ? 'Escolhendo pasta…' : 'Aceitar e escolher pasta'}</button>
          </>}>
          <b><PrivateText value={transfer.name} /></b> · {transferSize(transfer)}, de {peer(transfer.peerName)}
        </Card>;
      }
      case 'fileRequest': {
        const { request } = action;
        return <Card key={action.id} icon="file" title="Pedido de arquivo"
          expiresAtUtcMs={action.expiresAtUtcMs} now={now}
          actions={<>
            <button type="button" className="ui-button" disabled={disabled}
              onClick={() => void perform(action.id, () => connectApi.approveFileRequest(request.id, false))}>Recusar</button>
            <button type="button" className="ui-button ui-button-primary" disabled={disabled}
              onClick={() => void perform(action.id, () => connectApi.approveFileRequest(request.id, true),
                'O arquivo mudou, ficou indisponível ou o pedido expirou. Peça de novo no outro computador.')}>Autorizar envio</button>
          </>}>
          {peer(request.peerName)} pediu <b><PrivateText value={request.title} /></b>. Depois de autorizar, aceite o recebimento lá.
        </Card>;
      }
      case 'route': {
        const { offer } = action;
        return <Card key={action.id} icon="route" title="Usar fora de casa"
          expiresAtUtcMs={action.expiresAtUtcMs} now={now}
          actions={<>
            <button type="button" className="ui-button" disabled={disabled}
              onClick={() => void perform(action.id, () => connectApi.answerRoute(offer.id, null))}>Recusar</button>
            <button type="button" className="ui-button ui-button-primary" onClick={onReview}>Revisar pedido</button>
          </>}>
          {peer(offer.peerName)} quer se conectar a este computador também pela rede privada.
        </Card>;
      }
      case 'pairing': {
        const { pairing } = action;
        return <Card key={action.id} icon="connect" title={pairing.incoming ? 'Pedido de pareamento' : 'Pareamento em andamento'}
          expiresAtUtcMs={action.expiresAtUtcMs} now={now}
          actions={<button type="button" className="ui-button ui-button-primary" onClick={onReview}>Comparar código</button>}>
          {pairing.incoming ? <>{peer(pairing.name)} quer parear com este computador.</>
            : <>Confirme o código com {peer(pairing.name)}.</>}
        </Card>;
      }
      case 'outgoing': {
        const { transfer } = action;
        return <Card key={action.id} icon="connect" title="Aguardando o outro computador" tone="waiting"
          expiresAtUtcMs={action.expiresAtUtcMs} now={now}
          actions={<button type="button" className="ui-button" disabled={disabled}
            onClick={() => void perform(action.id, () => connectApi.cancelTransfer(transfer.id))}>Cancelar envio</button>}>
          <b><PrivateText value={transfer.name} /></b> para {peer(transfer.peerName)}. Aceite o recebimento no outro computador.
        </Card>;
      }
    }
  };

  const view = request && <Card key={request.id} icon="eye" title="Pedido para ver a sua tela"
    expiresAtUtcMs={request.expiresAtUtcMs} waitMs={60_000} now={now}
    actions={<>
      <button type="button" className="ui-button" disabled={busy !== undefined} onClick={() => void decide(request.id, 'refuse')}>Recusar</button>
      {request.control && <button type="button" className="ui-button" disabled={busy !== undefined}
        onClick={() => void decide(request.id, 'view')}>Só mostrar</button>}
      <button type="button" className="ui-button ui-button-primary" disabled={busy !== undefined}
        onClick={() => void decide(request.id, 'accept')}>{request.control ? 'Permitir controle' : 'Permitir'}</button>
    </>}>
    {asker ? <strong>{asker}</strong> : peer(request.name)} quer {askedText(request)}. Só aceite se você conhece quem está pedindo.
  </Card>;

  if (compact && !questions.length && !feedback && !request) {
    return <button type="button" className="pending-pill glass-surface glass-floating" onClick={() => {
      const section = document.getElementById('connect-pending-title');
      if (!section) { onReview(); return; }
      section.focus({ preventScroll: true });
      section.scrollIntoView({ block: 'start', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
    }}>
      <span aria-hidden="true" />{actions.length === 1 ? '1 pendência no Connect' : `${actions.length} pendências no Connect`}
    </button>;
  }

  // Uma pergunta tem prazo curto, então vem antes e ocupa o lugar dos cartões do Connect.
  const room = Math.max(0, 3 - questions.length - (request ? 1 : 0));
  const hidden = compact ? actions.length : Math.max(0, actions.length - room);
  return <section className="pending-tray glass-surface glass-floating" aria-label="Aguardando você" aria-live="polite">
    {view && <ul>{view}</ul>}
    {questions.length > 0 && <ul>{questions.slice(0, 3).map(ask)}</ul>}
    {!compact && actions.length > 0 && <ul>{actions.slice(0, room).map(card)}</ul>}
    {hidden > 0 && <button type="button" className="pending-more" onClick={onReview}>
      {compact || !room ? `${hidden} no Connect` : `Mais ${hidden} em Dispositivos`}</button>}
    {feedback && <p className="pending-feedback" role="alert">{feedback}
      {!actions.length && !questions.length && !request && <button type="button" className="ui-button" onClick={() => setFeedback('')}>Fechar</button>}</p>}
  </section>;
}
