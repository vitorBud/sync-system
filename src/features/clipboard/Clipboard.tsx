import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { pairedNames } from '../../core/connectivity';
import { onBackendChange } from '../../platform/changes';
import { macTitlebar, native } from '../../platform/window';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { formatDateTime } from '../memory/time';
import { clipboardApi, clipboardError, type Application, type Choices, type ClipboardPeer, type Overview, type Shortcut } from './api';
import { ClipboardHistory } from './ClipboardHistory';
import { activityText, activityTone, pauseText, sendText, shortcutText } from './text';
import './clipboard.css';

export type ClipboardEntry = { type: 'send' | 'pause' | 'resume' };

const pauses = [['15', '15 minutos'], ['60', '1 hora'], ['', 'Até eu retomar']] as const;

function Setting({ id, title, help, checked, disabled, onToggle }: {
  id: string; title: string; help: string; checked: boolean; disabled: boolean; onToggle: () => void;
}) {
  return <div className="setting-row">
    <div><strong id={id}>{title}</strong><p id={id + '-help'}>{help}</p></div>
    <button type="button" className="switch" role="switch" aria-checked={checked} aria-labelledby={id} aria-describedby={id + '-help'}
      disabled={disabled} onClick={onToggle}><span /></button>
  </div>;
}

function peerState(peer: ClipboardPeer) {
  if (peer.supported === false) return 'Precisa de uma versão mais nova do SYNC';
  return peer.responding ? 'Responde agora' : 'Sem comunicação recente';
}

function BlockedApplications({ blocked, busy, perform }: {
  blocked: Application[]; busy: boolean; perform: (work: () => Promise<Overview>, note: string) => void;
}) {
  const [open, setOpen] = useState<Application[]>();
  const [error, setError] = useState('');
  const read = () => {
    setError('');
    void clipboardApi.applications().then(setOpen).catch(cause => setError(clipboardError(cause)));
  };
  return <section className="module-panel glass-surface" aria-labelledby="clipboard-blocked-title">
    <h2 id="clipboard-blocked-title">O que nunca sai</h2>
    <p>Conteúdo que o aplicativo marca como oculto, gerenciadores de senha conhecidos e textos que parecem senha, chave ou token.
      Nenhuma detecção é perfeita: bloqueie também os aplicativos em que você copia dados delicados.</p>
    {blocked.length > 0 && <ul className="clipboard-blocked">
      {blocked.map(app => <li key={app.id}><span>{app.name}</span>
        <button type="button" className="ui-button" disabled={busy} aria-label={`Desbloquear ${app.name}`}
          onClick={() => perform(() => clipboardApi.unblock(app.id), 'Aplicativo desbloqueado.')}>Desbloquear</button></li>)}
    </ul>}
    {open ? <label className="clipboard-field">Bloquear um aplicativo aberto
      <select value="" disabled={busy || !open.length} onChange={event => {
        const app = open.find(item => item.id === event.target.value);
        if (!app) return;
        setOpen(undefined);
        perform(() => clipboardApi.block(app), 'Aplicativo bloqueado.');
      }}>
        <option value="">{open.length ? 'Escolha' : 'Nenhum aplicativo aberto'}</option>
        {open.map(app => <option key={app.id} value={app.id}>{app.name}</option>)}
      </select></label>
      : <button type="button" className="ui-button" disabled={busy || !native} onClick={read}><Icon name="add" />Bloquear aplicativo</button>}
    {error && <p className="control-feedback" role="alert">{error}</p>}
  </section>;
}

export function Clipboard({ entry, onOpenDevices }: { entry?: ClipboardEntry; onOpenDevices: () => void }) {
  const [overview, setOverview] = useState<Overview>();
  const [busy, setBusy] = useState(false);
  const [sending, setSending] = useState(false);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean }>();
  const latest = useRef(0);
  const consumed = useRef<ClipboardEntry>(undefined);
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const names = useMemo(() => pairedNames(remote?.settings.computers ?? [], status?.peers ?? []), [remote, status]);
  const nameOf = useCallback((fingerprint: string) => names.get(fingerprint) ?? 'Dispositivo pareado', [names]);

  const load = useCallback(() => {
    const id = ++latest.current;
    void clipboardApi.overview().then(next => { if (id === latest.current) setOverview(next); })
      .catch(cause => { if (id === latest.current) setFeedback({ text: clipboardError(cause), error: true }); });
  }, []);
  useEffect(() => {
    load();
    const stop = onBackendChange(['clipboard:changed', 'connect:changed'], load);
    return () => { latest.current++; stop(); };
  }, [load]);
  useEffect(() => {
    if (!feedback || feedback.error) return;
    const timer = window.setTimeout(() => setFeedback(undefined), 8_000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  const perform = useCallback(async (work: () => Promise<Overview>, text: string) => {
    setBusy(true);
    setFeedback(undefined);
    try {
      const next = await work();
      latest.current++;
      setOverview(next);
      setFeedback({ text });
    } catch (cause) { setFeedback({ text: clipboardError(cause), error: true }); }
    finally { setBusy(false); }
  }, []);

  const send = useCallback(async (fingerprint: string | null) => {
    setSending(true);
    setFeedback(undefined);
    try { setFeedback(sendText(await clipboardApi.send(fingerprint), nameOf)); }
    catch (cause) { setFeedback({ text: clipboardError(cause), error: true }); }
    finally { setSending(false); load(); }
  }, [load, nameOf]);

  // Pedido vindo da central de comandos. Vale uma vez.
  useEffect(() => {
    if (!entry || !overview || entry === consumed.current) return;
    consumed.current = entry;
    if (entry.type === 'send') void send(null);
    else if (entry.type === 'pause') void perform(() => clipboardApi.pause(null), 'Área de transferência pausada.');
    else void perform(clipboardApi.resume, 'Área de transferência retomada.');
  }, [entry, overview, perform, send]);

  function choose(next: Partial<Choices>, text: string) {
    if (!overview) return;
    const { enabled, automatic, images, history, keepHours, shortcut } = { ...overview, ...next };
    void perform(() => clipboardApi.choose({ enabled, automatic, images, history, keepHours, shortcut }), text);
  }

  const enabled = !!overview?.enabled;
  const active = enabled || !!overview?.history;
  const locked = !native || busy || !overview || !!overview.issue;
  const receivers = overview?.peers.filter(peer => peer.send) ?? [];
  const blockedReason = !enabled ? 'Ligue o compartilhamento para enviar' : overview?.paused ? 'Retome para enviar'
    : !receivers.length ? 'Marque Enviar em um computador' : undefined;

  return <div className="module clipboard-view">
    <header className="module-header"><h1>Área de transferência</h1>
      <div className="device-actions">
        {active && (overview?.paused
          ? <button type="button" className="ui-button" disabled={locked} onClick={() => void perform(clipboardApi.resume, 'Área de transferência retomada.')}>Retomar</button>
          : <label className="clipboard-pause"><span className="sensitive-sr-only">Pausar a área de transferência</span>
            <select value="choose" disabled={locked} onChange={event => {
              const minutes = event.target.value;
              void perform(() => clipboardApi.pause(minutes ? Number(minutes) : null), 'Área de transferência pausada.');
            }}>
              <option value="choose" disabled>Pausar…</option>
              {pauses.map(([minutes, label]) => <option key={label} value={minutes}>{label}</option>)}
            </select></label>)}
        <button type="button" className="ui-button ui-button-primary" disabled={locked || sending || !!blockedReason}
          title={blockedReason} aria-description={blockedReason} onClick={() => void send(null)}><Icon name="send" />{sending ? 'Enviando…' : 'Enviar agora'}</button>
      </div>
    </header>

    {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}
      {!overview && <> <button type="button" className="ui-button" onClick={() => { setFeedback(undefined); load(); }}>Tentar de novo</button></>}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para usar a área de transferência.</p>}
    {!overview && !feedback && <p className="module-note motion-loading" role="status">Consultando a área de transferência…</p>}
    {overview?.issue && <p className="control-feedback" role="alert">{overview.issue}</p>}
    {active && overview?.paused && overview.pausedUntilUtcMs != null && <p className="control-feedback" role="status">
      {pauseText(overview.pausedUntilUtcMs, Date.now(), formatDateTime)} Nada é lido, enviado nem recebido.</p>}
    {active && overview && overview.access !== 'allowed' && <p className="control-feedback" role="status">
      O macOS {overview.access === 'denied' ? 'impede o SYNC de ler' : 'pergunta antes de cada leitura do SYNC'}, então o envio automático e o histórico esperam.
      Em Ajustes do Sistema, abra Privacidade e Segurança, Colar de Outros Apps, e permita o Sync System.</p>}

    {overview && <>
      <section className="module-panel glass-surface" aria-labelledby="clipboard-sharing-title">
        <h2 id="clipboard-sharing-title">Compartilhamento</h2>
        <Setting id="clipboard-enabled" title="Compartilhar com meus computadores" checked={enabled} disabled={locked}
          help="Permite enviar quando você pedir e receber dos computadores que você marcar."
          onToggle={() => choose({ enabled: !enabled, ...(enabled && { automatic: false }) },
            enabled ? 'Compartilhamento desligado.' : 'Compartilhamento ligado. Escolha os computadores abaixo.')} />
        <Setting id="clipboard-automatic" title="Enviar cada cópia sozinho" checked={overview.automatic} disabled={locked || !enabled}
          help="Tudo o que você copiar sai na hora para os computadores com Enviar marcado, sem perguntar."
          onToggle={() => choose({ automatic: !overview.automatic }, overview.automatic ? 'Envio automático desligado.' : 'Envio automático ligado. Vale para as próximas cópias.')} />
        <Setting id="clipboard-images" title="Incluir imagens" checked={overview.images} disabled={locked || !enabled}
          help="Até 8 MB, sem autor, local ou outros dados da imagem." onToggle={() => choose({ images: !overview.images }, 'Preferência de imagens salva.')} />
        <div className="setting-row">
          <div><strong id="clipboard-shortcut">Atalho para enviar</strong>
            <p id="clipboard-shortcut-help">Funciona em qualquer aplicativo. O resultado chega como notificação.</p></div>
          <select aria-labelledby="clipboard-shortcut" aria-describedby="clipboard-shortcut-help" value={overview.shortcut ?? ''} disabled={locked || !enabled}
            onChange={event => choose({ shortcut: (event.target.value || null) as Shortcut | null }, 'Atalho salvo.')}>
            <option value="">Sem atalho</option>
            {(['c', 'e', 's'] as const).map(key => <option key={key} value={key}>{shortcutText(key, macTitlebar)}</option>)}
          </select>
        </div>
      </section>

      <section className="module-panel glass-surface" aria-labelledby="clipboard-peers-title">
        <h2 id="clipboard-peers-title">Computadores</h2>
        {overview.peers.length ? <>
          <p>Cada direção é uma escolha. O outro computador também precisa marcar Receber.</p>
          <ul className="clipboard-peers">
            {overview.peers.map(peer => {
              const name = nameOf(peer.fingerprint);
              const allow = (send: boolean, receive: boolean) => void perform(() => clipboardApi.allow(peer.fingerprint, send, receive), `Permissões de ${name} salvas.`);
              return <li key={peer.fingerprint}>
                <div><strong>{name}</strong><small>{peerState(peer)}</small></div>
                <div className="clipboard-directions" role="group" aria-label={`Permissões de ${name}`}>
                  <label className="check-label"><input type="checkbox" checked={peer.send} disabled={locked}
                    onChange={() => allow(!peer.send, peer.receive)} />Enviar</label>
                  <label className="check-label"><input type="checkbox" checked={peer.receive} disabled={locked}
                    onChange={() => allow(peer.send, !peer.receive)} />Receber</label>
                </div>
                <button type="button" className="ui-button" aria-label={`Enviar agora para ${name}`}
                  disabled={locked || sending || !enabled || overview.paused || !peer.send || !peer.responding || peer.supported === false}
                  onClick={() => void send(peer.fingerprint)}><Icon name="send" />Enviar agora</button>
              </li>;
            })}
          </ul>
        </> : <div className="module-empty"><p>Nenhum computador pareado. Pareie um para trocar textos, links e imagens.</p>
          <button type="button" className="ui-button" onClick={onOpenDevices}><Icon name="devices" />Abrir Dispositivos</button></div>}
      </section>

      <BlockedApplications blocked={overview.blocked} busy={locked} perform={(work, text) => void perform(work, text)} />
      <ClipboardHistory overview={overview} busy={locked} nameOf={nameOf} choose={choose} />

      {overview.activity.length > 0 && <section className="module-panel glass-surface" aria-labelledby="clipboard-activity-title">
        <h2 id="clipboard-activity-title">Atividade recente</h2>
        <p>Só o resultado, sem o conteúdo. Some ao fechar o SYNC.</p>
        <ul className="clipboard-activity">
          {overview.activity.map((item, index) => <li key={`${item.atUtcMs}-${item.peer}-${index}`} data-tone={activityTone(item.outcome)}>
            <span>{activityText(item, item.peer ? nameOf(item.peer) : '')}</span><small>{formatDateTime(item.atUtcMs)}</small></li>)}
        </ul>
      </section>}
    </>}
  </div>;
}
