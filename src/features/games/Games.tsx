import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { DialogError, FeedbackContext, type Feedback } from '../../components/feedback';
import { Icon } from '../../components/layout/Icon';
import { pairedNames } from '../../core/connectivity';
import { useListMotion } from '../../design-system/motion/useListMotion';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveInput } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { onBackendChange } from '../../platform/changes';
import { macTitlebar, native } from '../../platform/window';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { gamesApi, gamesError, type GameSource, type Library, type Title, type Trip } from './api';
import { GameArtwork } from './GameArtwork';
import { GameDetails } from './GameDetails';
import { GamePeers } from './GamePeers';
import { GameSettings } from './GameSettings';
import { GameStats } from './GameStats';
import { PlayThere } from './PlayThere';
import { activityText, everything, factText, gamesText, matching, ordered, orders, shelfNotices, sourceNames, sourceOrder, sourcesOf, travelling, type Filter, type Order } from './text';
import './games.css';

export type GamesEntry = { type: 'search'; query: string } | { type: 'refresh' } | { type: 'play'; fingerprint: string };
/** Verdadeiro quando terminou sem erro. O texto só aparece se a ação não devolver falso. */
export type Perform = (work: () => Promise<unknown>, text?: string) => Promise<boolean>;

const tabs = { games: 'Jogos', computers: 'Computadores', stats: 'Resumo', settings: 'Ajustes' } as const;
type Tab = keyof typeof tabs;
const PAGE = 120;

export function Games({ entry, onOpenGuide, onOpenDevices, onOpenStorage }: {
  entry?: GamesEntry; onOpenGuide: () => void; onOpenDevices: () => void; onOpenStorage: () => void;
}) {
  const [library, setLibrary] = useState<Library>();
  const [trip, setTrip] = useState<Trip>();
  const [tab, setTab] = useState<Tab>('games');
  const [filter, setFilter] = useState<Filter>(entry?.type === 'search' ? { ...everything, query: entry.query } : everything);
  const [order, setOrder] = useState<Order>('name');
  const [shown, setShown] = useState(PAGE);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>();
  const [opened, setOpened] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [destination, setDestination] = useState<string>();
  const latest = useRef(0);
  const consumed = useRef<GamesEntry>(undefined);
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const names = useMemo(() => pairedNames(remote?.settings.computers ?? [], status?.peers ?? []), [remote, status]);
  const nameOf = useCallback((fingerprint: string) => names.get(fingerprint) ?? 'Dispositivo pareado', [names]);

  const load = useCallback(async (fresh = false) => {
    if (!native) return;
    const id = ++latest.current;
    const [next, going] = await Promise.all([gamesApi.library(fresh), gamesApi.trip()]);
    if (id !== latest.current) return;
    setLibrary(next);
    setTrip(going ?? undefined);
  }, []);
  useEffect(() => {
    const refresh = () => { void load().catch(cause => setFeedback({ text: gamesError(cause), error: true })); };
    refresh();
    const stop = onBackendChange(['games:changed'], refresh);
    return () => { latest.current++; stop(); };
  }, [load]);

  const perform = useCallback<Perform>(async (work, text = '') => {
    setBusy(true);
    setFeedback(undefined);
    let fine = false;
    try {
      if (await work() !== false && text) setFeedback({ text });
      fine = true;
      await load();
    } catch (cause) { setFeedback({ text: maskedText(gamesError(cause)), error: true }); }
    finally { setBusy(false); }
    return fine;
  }, [load]);

  // Pedido vindo da busca ou da central de comandos. Vale uma vez.
  useEffect(() => {
    if (!entry || entry === consumed.current) return;
    consumed.current = entry;
    if (entry.type === 'play') setDestination(entry.fingerprint);
    else setTab('games');
    if (entry.type === 'search') { setFilter({ ...everything, query: entry.query }); setShown(PAGE); }
    if (entry.type === 'refresh') void perform(() => load(true), 'Biblioteca atualizada.');
  }, [entry, load, perform]);

  const titles = useMemo(() => library?.titles ?? [], [library]);
  const visible = useMemo(() => ordered(matching(titles, filter), order), [titles, filter, order]);
  const page = useMemo(() => visible.slice(0, shown), [visible, shown]);
  const list = useListMotion(page);
  // A chave de um jogo ou de um computador não vai para o documento.
  const motionKeys = useMemo(() => new Map(titles.map((title, index) => [title.key, index])), [titles]);
  const last = useMemo(() => titles.filter(title => title.copies.length && title.lastActivity)
    .reduce<Title | undefined>((best, title) => !best || title.lastActivity!.atUtcMs > best.lastActivity!.atUtcMs ? title : best, undefined), [titles]);
  const selected = titles.find(title => title.key === opened);
  const sources = sourceOrder.filter(source => titles.some(title => sourcesOf(title).includes(source)));
  const places = library?.computers.filter(computer => computer.games > 0).map(computer => computer.fingerprint) ?? [];
  const filtering = filter.favorites || !!filter.source || !!filter.place || !!filter.collection || !!filter.query.trim();
  const narrow = (change: Partial<Filter>) => { setFilter(current => ({ ...current, ...change })); setShown(PAGE); };
  const locked = !native || busy || !library;

  function play(id: string) {
    void perform(async () => { setFeedback({ text: maskedText(await gamesApi.launch(id)) }); });
  }

  return <FeedbackContext.Provider value={feedback}><div className="module games-view">
    <header className="module-header"><h1>Biblioteca de jogos</h1>
      <div className="module-tools">
        <button type="button" className="ui-button" onClick={onOpenGuide}>Como adicionar jogos</button>
        <button type="button" className="ui-button" disabled={locked} onClick={() => void perform(() => load(true), 'Biblioteca atualizada.')}><Icon name="sync" />Atualizar</button>
        <button type="button" className="ui-button ui-button-primary" disabled={locked} onClick={() => setAdding(true)}><Icon name="add" />Adicionar jogo</button>
      </div>
    </header>
    {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para carregar sua biblioteca.</p>}
    {native && !library && !feedback && <div>
      <p className="module-note motion-loading" role="status">Procurando os jogos instalados…</p>
      <div className="games-loading" aria-hidden="true"><span className="motion-skeleton" /><span className="motion-skeleton" /><span className="motion-skeleton" /></div>
    </div>}

    {trip && !destination && <section className="module-panel glass-surface trip-notice" aria-labelledby="trip-title">
      <div><h2 id="trip-title">Jogar em {nameOf(trip.fingerprint)}</h2>
        <p className={travelling(trip) ? 'motion-loading' : undefined}>{travelling(trip) ? 'Em andamento.' : trip.phase === 'ready' ? 'Respondeu. Falta abrir o acesso remoto.' : trip.phase === 'cancelled' ? 'Você parou.' : 'Não foi possível confirmar a comunicação.'}</p></div>
      <button type="button" className="ui-button" onClick={() => setDestination(trip.fingerprint)}>Ver as fases</button>
    </section>}

    {library && <>
      <div className="segmented-control glass-surface games-tabs" role="group" aria-label="Partes da Biblioteca" data-tab={tab}>
        {(Object.keys(tabs) as Tab[]).map(key => <button key={key} type="button" aria-pressed={tab === key} onClick={() => setTab(key)}>{tabs[key]}</button>)}
      </div>
      {library.recordsUnavailable && <p className="control-feedback" role="alert">O registro de jogos deste computador não abriu. Tempos, coleções, Steam e as listas de outros computadores ficam de fora até ele voltar.</p>}

      {tab === 'games' && <>
        {shelfNotices(library.shelves).map(notice => <p className="module-note games-notice" key={notice}><Icon name="info" />{notice}</p>)}
        {last && !filtering && <section className="glass-surface resume-card" aria-labelledby="resume-title">
          <GameArtwork key={last.key} game={last} compact />
          <div className="resume-info"><span>Jogar de novo</span><h2 id="resume-title"><PrivateText value={last.name} /></h2>
            <p>{sourceNames[last.copies[0].source]} · {activityText(last.lastActivity!)}</p></div>
          <button type="button" className="ui-button ui-button-primary" disabled={busy} aria-label={'Jogar de novo: ' + maskedText(last.name)} onClick={() => play(last.copies[0].id)}>Jogar</button>
        </section>}

        {titles.length > 0 && <div className="games-toolbar">
          <input className="search-input" aria-label="Buscar na biblioteca" type="search" placeholder="Buscar na biblioteca…" value={filter.query} onChange={event => narrow({ query: event.target.value })} />
          <button type="button" className="ui-button" aria-pressed={filter.favorites} onClick={() => narrow({ favorites: !filter.favorites })}>{filter.favorites ? '★' : '☆'} Favoritos</button>
          {sources.length > 1 && <select aria-label="Plataforma" value={filter.source} onChange={event => narrow({ source: event.target.value as GameSource | '' })}>
            <option value="">Todas as plataformas</option>{sources.map(source => <option key={source} value={source}>{sourceNames[source]}</option>)}</select>}
          {places.length > 0 && <select aria-label="Computador" value={filter.place === 'here' ? 'here' : places.indexOf(filter.place)}
            onChange={event => narrow({ place: event.target.value === 'here' ? 'here' : places[Number(event.target.value)] ?? '' })}>
            <option value={-1}>Todos os computadores</option><option value="here">Este computador</option>
            {places.map((place, index) => <option key={place} value={index}>{nameOf(place)}</option>)}</select>}
          {library.collections.length > 0 && <select aria-label="Coleção" value={filter.collection} onChange={event => narrow({ collection: event.target.value })}>
            <option value="">Todas as coleções</option>{library.collections.map(item => <option key={item.id} value={item.id}>{maskedText(item.name)}</option>)}</select>}
          <select aria-label="Ordenar por" value={order} onChange={event => { setOrder(event.target.value as Order); setShown(PAGE); }}>
            {(Object.keys(orders) as Order[]).map(key => <option key={key} value={key}>Ordem: {orders[key]}</option>)}</select>
        </div>}
        {filtering && titles.length > 0 && <p className="module-note games-found" role="status">{visible.length ? gamesText(visible.length) : 'Nenhum jogo corresponde aos filtros.'}
          <button type="button" className="text-link" onClick={() => narrow(everything)}>Limpar filtros</button></p>}

        <div className="games-list" ref={list}>
          {page.map(title => <Tile key={title.key} title={title} motionKey={motionKeys.get(title.key)} order={order} busy={busy} nameOf={nameOf}
            onOpen={() => setOpened(title.key)} onPlay={play} onPlayThere={setDestination}
            onFavorite={() => void perform(() => gamesApi.favorite(title.key, !title.favorite))} />)}
        </div>
        {visible.length > page.length && <button type="button" className="ui-button games-more" onClick={() => setShown(value => value + PAGE)}>Mostrar mais {Math.min(PAGE, visible.length - page.length)}</button>}
        {!titles.length && <section className="module-empty"><h2>Nenhum jogo encontrado</h2>
          <p>{macTitlebar ? 'No Mac, o SYNC procura a Steam e os aplicativos marcados como jogos.' : 'O SYNC procura Steam, Epic Games, Xbox, GOG, Ubisoft Connect, EA App e Battle.net.'} Para os outros, use Adicionar jogo ou escolha uma pasta em Ajustes.</p></section>}
      </>}
      {tab === 'computers' && <GamePeers library={library} busy={busy} perform={perform} nameOf={nameOf} onPlayThere={setDestination} onOpenDevices={onOpenDevices}
        onShow={fingerprint => { narrow({ ...everything, place: fingerprint }); setTab('games'); }} />}
      {tab === 'stats' && <GameStats library={library} onOpenStorage={onOpenStorage} onOpenSettings={() => setTab('settings')} />}
      {tab === 'settings' && <GameSettings library={library} busy={busy} perform={perform} say={text => setFeedback({ text })} />}
    </>}

    {selected && library && <GameDetails title={selected} library={library} busy={busy} perform={perform} nameOf={nameOf}
      onPlay={play} onPlayThere={setDestination} onClose={() => setOpened(undefined)} />}
    {adding && <AddGame busy={busy} perform={perform} onClose={() => setAdding(false)} />}
    {destination && <PlayThere fingerprint={destination} computer={nameOf(destination)} trip={trip?.fingerprint === destination ? trip : undefined} busy={busy}
      perform={perform} onTrip={setTrip} onClose={() => setDestination(undefined)} />}
  </div></FeedbackContext.Provider>;
}

function Tile({ title, motionKey, order, busy, nameOf, onOpen, onPlay, onPlayThere, onFavorite }: {
  title: Title; motionKey?: number; order: Order; busy: boolean; nameOf: (fingerprint: string) => string;
  onOpen: () => void; onPlay: (id: string) => void; onPlayThere: (fingerprint: string) => void; onFavorite: () => void;
}) {
  const name = maskedText(title.name);
  const [here] = title.copies;
  const elsewhere = [...new Set(title.elsewhere.map(copy => copy.fingerprint))];
  const running = title.copies.some(copy => copy.running);
  return <article data-motion-key={motionKey} className="glass-surface game-tile">
    <div className="game-tile-cover">
      <GameArtwork game={title} />
      <button type="button" className={'fav-btn' + (title.favorite ? ' active' : '')} aria-label={'Favorito: ' + name} aria-pressed={title.favorite}
        title={title.favorite ? 'Remover dos favoritos' : 'Adicionar aos favoritos'} disabled={busy} onClick={onFavorite}>{title.favorite ? '★' : '☆'}</button>
    </div>
    <div className="game-tile-body">
      <h2><PrivateText value={title.name} /></h2>
      <div className="game-tile-facts">
        <span className="source-tag">{sourcesOf(title).map(source => sourceNames[source]).join(' · ')}</span>
        {elsewhere.length > 0 && <span className="source-tag game-place"><Icon name="devices" />{here && 'Aqui e em '}{elsewhere.map(nameOf).join(', ')}</span>}
        <span className="source-tag">{running ? 'Aberto agora' : factText(title, order)}</span>
      </div>
      <div className="game-row-actions">
        {here ? <button type="button" className="ui-button game-play" aria-label={'Jogar ' + name} disabled={busy} onClick={() => onPlay(here.id)}>Jogar</button>
          : <button type="button" className="ui-button game-play" aria-label={`Jogar ${name} em ${nameOf(elsewhere[0])}`} disabled={busy} onClick={() => onPlayThere(elsewhere[0])}>Jogar lá</button>}
        <button type="button" className="ui-button" aria-label={'Detalhes de ' + name} title="Detalhes" onClick={onOpen}><Icon name="info" /></button>
      </div>
    </div>
  </article>;
}

function AddGame({ busy, perform, onClose }: { busy: boolean; perform: Perform; onClose: () => void }) {
  const [name, setName] = useState('');
  const [args, setArgs] = useState('');
  return <Dialog title="Adicionar jogo" busy={busy} onCancel={onClose}
    description={macTitlebar ? 'Escolha o aplicativo do jogo no seletor do Mac.' : 'Escolha o programa do jogo ou um atalho.'}>
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      let added = false;
      if (await perform(async () => { added = await gamesApi.addGame(name, args); return added; }, 'Jogo adicionado à Biblioteca.') && added) close(onClose);
    }}>
      <DialogError />
      <label>Nome (opcional)<input autoFocus maxLength={200} value={name} disabled={busy} placeholder="Se ficar vazio, usa o nome do arquivo" onChange={event => setName(event.target.value)} /></label>
      {!macTitlebar && <details><summary>Opções de inicialização</summary>
        <SensitiveInput kind="secret" label="Argumentos" value={args} disabled={busy} onChange={setArgs} /></details>}
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy}><Icon name="folder" />Escolher arquivo</button>
      </div>
    </form>}
  </Dialog>;
}
