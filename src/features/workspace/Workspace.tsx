import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { pairedNames } from '../../core/connectivity';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { workspaceApi, workspaceError, type Details, type Offer, type Overview } from './api';
import { ContinueHere } from './ContinueHere';
import { FeedbackContext, type Feedback } from '../../components/feedback';
import { SpaceDecisions } from './SpaceDecisions';
import { SpaceFiles } from './SpaceFiles';
import { SpaceGit } from './SpaceGit';
import { SpaceHeader } from './SpaceHeader';
import { SpacePeers } from './SpacePeers';
import { continuations, decisions, reopenText } from './text';
import './workspace.css';

export type WorkspaceEntry = { type: 'add' } | { type: 'open' | 'reopen'; id: string };
export type Perform = (work: () => Promise<unknown>, text?: string) => Promise<boolean>;

export function Workspace({ entry, onOpenDevices }: { entry?: WorkspaceEntry; onOpenDevices: () => void }) {
  const [overview, setOverview] = useState<Overview>();
  const [details, setDetails] = useState<{ id: string; value: Details }>();
  const [chosen, setChosen] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>();
  const latest = useRef(0);
  const consumed = useRef<WorkspaceEntry>(undefined);
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const names = useMemo(() => pairedNames(remote?.settings.computers ?? [], status?.peers ?? []), [remote, status]);
  const nameOf = useCallback((peer: string | null) => (peer && names.get(peer)) || 'Dispositivo pareado', [names]);

  const spaces = overview?.spaces ?? [];
  const space = spaces.find(item => item.id === chosen) ?? spaces[0];
  const id = space?.id;

  const load = useCallback(async () => {
    const turn = ++latest.current;
    try {
      const next = await workspaceApi.overview();
      if (turn !== latest.current) return;
      setOverview(next);
      const open = next.spaces.find(item => item.id === chosen) ?? next.spaces[0];
      const value = open && await workspaceApi.details(open.id);
      if (turn === latest.current) setDetails(open && value && { id: open.id, value });
    } catch (cause) { if (turn === latest.current) setFeedback({ text: workspaceError(cause), error: true }); }
  }, [chosen]);
  useEffect(() => {
    void load();
    const stop = onBackendChange(['workspace:changed', 'connect:changed'], () => void load());
    return () => { latest.current++; stop(); };
  }, [load]);
  const moving = spaces.some(item => item.links.some(link => link.progress));
  useEffect(() => {
    if (!moving) return;
    const timer = window.setInterval(() => void load(), 1_000);
    return () => window.clearInterval(timer);
  }, [moving, load]);

  useEffect(() => {
    if (!feedback || feedback.error) return;
    const timer = window.setTimeout(() => setFeedback(undefined), 8_000);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  const perform = useCallback<Perform>(async (work, text = '') => {
    setBusy(true);
    setFeedback(undefined);
    try {
      const done = await work() !== false;
      if (done && text) setFeedback({ text });
      return done;
    } catch (cause) {
      setFeedback({ text: workspaceError(cause), error: true });
      return false;
    } finally { setBusy(false); void load(); }
  }, [load]);

  // Leva a leitura e o teclado até o projeto escolhido.
  const show = useCallback((space: string) => {
    setChosen(space);
    window.requestAnimationFrame(() => {
      const title = document.getElementById('workspace-space-title');
      title?.focus({ preventScroll: true });
      title?.closest('section')?.scrollIntoView({ block: 'start' });
    });
  }, []);

  const add = useCallback(() => perform(async () => {
    const added = await workspaceApi.add();
    if (added) setChosen(added);
    return !!added;
  }, 'Projeto adicionado. Nada é dividido até você escolher um computador.'), [perform]);
  const join = (offer: Offer) => perform(async () => {
    const joined = await workspaceApi.join(offer.peer, offer.id);
    if (joined) setChosen(offer.id);
    return joined;
  }, offer.sends ? 'Pasta escolhida. A prévia aparece antes de qualquer cópia.' : 'Pasta escolhida. Os arquivos chegam quando o envio for ligado lá.');
  const reopen = useCallback(async (space: string) => {
    setBusy(true);
    setFeedback(undefined);
    try { const { text, error } = reopenText(await workspaceApi.reopen(space)); setFeedback({ text: maskedText(text), error }); }
    catch (cause) { setFeedback({ text: workspaceError(cause), error: true }); }
    finally { setBusy(false); }
  }, []);

  // Pedido vindo da central de comandos ou da Visão Geral. Vale uma vez.
  useEffect(() => {
    if (!entry || !overview || entry === consumed.current) return;
    consumed.current = entry;
    if (entry.type === 'add') { void add(); return; }
    if (!overview.spaces.some(item => item.id === entry.id)) return;
    show(entry.id);
    if (entry.type === 'reopen') void reopen(entry.id);
  }, [entry, overview, add, reopen, show]);

  const locked = !native || busy || !overview;
  const offers = continuations(overview?.offers ?? []);
  const open = details?.id === id ? details?.value : undefined;

  const received = overview?.offers.filter(offer => offer.id === id).map(offer => offer.receivedAtUtcMs) ?? [];

  return <FeedbackContext.Provider value={feedback}><div className="module workspace-view">
    <header className="module-header"><h1>Workspace</h1>
      <button type="button" className={'ui-button' + (overview && !spaces.length && !offers.length ? ' ui-button-primary' : '')} disabled={locked}
        onClick={() => void add()}><Icon name="add" />Adicionar projeto</button>
    </header>
    {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para usar o Workspace.</p>}
    {!overview && !feedback && <p className="module-note motion-loading" role="status">Consultando seus projetos…</p>}

    {offers.length > 0 && <ContinueHere offers={offers} spaces={spaces} nameOf={nameOf} busy={locked} onJoin={offer => void join(offer)}
      onOpen={show} onReopen={space => void reopen(space)}
      onAdopt={(offer, url) => void perform(() => workspaceApi.adoptLink(offer.id, offer.peer, url), 'Página incluída na sua sessão.')} />}

    {overview && !spaces.length && <section className="module-panel glass-surface" aria-labelledby="workspace-first-title">
      <h2 id="workspace-first-title">Continue um projeto em outro computador</h2>
      <p>Escolha a pasta de um projeto e com quem dividir. O outro computador mostra onde você parou e pode receber os arquivos.</p>
      <ul className="workspace-promises">
        <li><Icon name="shield" />Chaves, senhas e .env nunca saem daqui.</li>
        <li><Icon name="copy" />Se os dois lados mudarem, as duas versões ficam guardadas.</li>
        <li><Icon name="branch" />O histórico do Git só viaja pelo próprio Git.</li>
      </ul>
      {!overview.peers.length && <button type="button" className="ui-button" onClick={onOpenDevices}><Icon name="devices" />Parear um computador</button>}
    </section>}

    {spaces.length > 1 && <nav className="workspace-tabs" aria-label="Projetos">
      {spaces.map(item => {
        const waiting = decisions(item);
        return <button key={item.id} type="button" aria-current={item.id === id || undefined} onClick={() => setChosen(item.id)}>
          <Icon name="workspace" /><span>{maskedText(item.name)}</span>
          {waiting > 0 && <small>{waiting === 1 ? '1 decisão' : `${waiting} decisões`}</small>}</button>;
      })}
    </nav>}

    {space && <div className="workspace-open" key={space.id}>
      <SpaceHeader space={space} busy={locked} perform={perform} onReopen={() => void reopen(space.id)} />
      <SpaceDecisions space={space} conflicts={open?.conflicts} nameOf={nameOf} busy={locked} perform={perform} />
      <SpacePeers space={space} peers={overview!.peers} offers={overview!.offers} nameOf={nameOf} busy={locked} perform={perform} onOpenDevices={onOpenDevices} />
      <SpaceGit space={space} revision={[space.branch, space.readAtUtcMs, ...received].join()} nameOf={nameOf} busy={locked} perform={perform} />
      <SpaceFiles space={space} details={open} nameOf={nameOf} busy={locked} perform={perform} />
    </div>}
  </div></FeedbackContext.Provider>;
}
