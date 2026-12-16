import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { GameArtwork } from './GameArtwork';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { useListMotion } from '../../design-system/motion/useListMotion';
import { native, windowsDesktop } from '../../platform/window';
import {
  addCustomGame, addScanFolder, launchGame, pickGameFile, pickGameFolder,
  readGamesCatalog, removeCustomGame, removeScanFolder, toggleGameFavorite,
  type GameEntry, type GameSource, type GamesCatalog,
} from './api';

const sourceLabels: Record<GameSource, string> = {
  steam: 'Steam',
  epic: 'Epic Games',
  xbox: 'Xbox',
  folder: 'Pasta',
  manual: 'Atalho',
};

const emptyGame = { name: '', path: '', args: '' };
const lastGameKey = 'sync.games.lastLaunched';

function readLastGame() {
  try { return localStorage.getItem(lastGameKey); }
  catch { return null; }
}

function nameFromPath(path: string) {
  return (path.split(/[\\/]/).pop() ?? '').replace(/\.(exe|lnk|url)$/i, '');
}

export function Games({ search, onOpenGuide }: { search?: { query: string }; onOpenGuide?: () => void }) {
  const [catalog, setCatalog] = useState<GamesCatalog | null>(null);
  const [query, setQuery] = useState(search?.query ?? '');
  const lastSearch = useRef(search);
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [busy, setBusy] = useState(false);
  const [managingFolders, setManagingFolders] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [error, setError] = useState('');
  const [gameDraft, setGameDraft] = useState<typeof emptyGame | null>(null);
  const motionKeys = useMemo(() => new Map(catalog?.games.map((game, index) => [game.id, index])), [catalog?.games]);
  const [lastGameId, setLastGameId] = useState(readLastGame);
  const [folderInput, setFolderInput] = useState('');

  useEffect(() => {
    if (search && search !== lastSearch.current) {
      lastSearch.current = search;
      setQuery(search.query);
      setFavoritesOnly(false);
    }
  }, [search]);

  useEffect(() => {
    let active = true;
    setBusy(true);
    void readGamesCatalog().then(result => {
      if (active) setCatalog(result);
    }).catch(err => {
      if (active) setError(String(err instanceof Error ? err.message : err));
    }).finally(() => {
      if (active) setBusy(false);
    });
    return () => { active = false; };
  }, []);

  const { filtered, favoriteCount } = useMemo(() => {
    const games = catalog?.games ?? [];
    const term = query.trim().toLocaleLowerCase('pt-BR');
    const matching = games.filter(game => (
      (!favoritesOnly || game.favorite) &&
      (!term || game.name.toLocaleLowerCase('pt-BR').includes(term) ||
        sourceLabels[game.source].toLocaleLowerCase('pt-BR').includes(term))
    ));
    return { filtered: matching, favoriteCount: games.filter(game => game.favorite).length };
  }, [catalog, query, favoritesOnly]);
  const gamesList = useListMotion(filtered);

  async function runAction(action: () => Promise<void>) {
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      await action();
    } catch (err) {
      setError(String(err instanceof Error ? err.message : err));
    } finally {
      setBusy(false);
    }
  }

  function addFromPicker() {
    return runAction(async () => {
      const path = await pickGameFile();
      if (path) setGameDraft({ ...emptyGame, path, name: nameFromPath(path) });
    });
  }

  function browseFolder() {
    return runAction(async () => {
      const path = await pickGameFolder();
      if (path) setFolderInput(path);
    });
  }

  function play(game: GameEntry) {
    return runAction(async () => {
      setFeedback(await launchGame(game.id));
      setLastGameId(game.id);
      try { localStorage.setItem(lastGameKey, game.id); }
      catch { /* Keep the shortcut usable for this session if storage is unavailable. */ }
    });
  }

  function favorite(game: GameEntry) {
    return runAction(async () => {
      const favorite = await toggleGameFavorite(game.id);
      setCatalog(current => current && {
        ...current,
        games: current.games.map(entry => entry.id === game.id ? { ...entry, favorite } : entry)
          .sort((a, b) => Number(b.favorite) - Number(a.favorite) || a.name.localeCompare(b.name, 'pt-BR')),
      });
    });
  }

  function saveGame(draft: typeof emptyGame) {
    return runAction(async () => {
      await addCustomGame(draft.name, draft.path, draft.args);
      setGameDraft(null);
      setQuery('');
      setFavoritesOnly(false);
      setCatalog(await readGamesCatalog());
      setFeedback('Jogo adicionado à biblioteca.');
    });
  }

  const lastGame = catalog?.games.find(game => game.id === lastGameId);

  return <div className="module library">
    <header className="module-header">
      <h1>Biblioteca de jogos</h1>
      <div className="module-tools">
        {onOpenGuide && <button type="button" className="ui-button" onClick={onOpenGuide}>Como adicionar jogos</button>}
        <button type="button" className="ui-button" disabled={busy} onClick={() => void runAction(async () => {
          setCatalog(await readGamesCatalog());
        })}>Atualizar biblioteca</button>
        <button type="button" className="ui-button ui-button-primary" disabled={!native || busy || gameDraft !== null}
          onClick={() => windowsDesktop ? void addFromPicker() : setGameDraft({ ...emptyGame })}>
          <Icon name="add" /> Adicionar jogo
        </button>
      </div>
    </header>

    {error && <p className="control-feedback" role="alert">{maskedText(error)}</p>}
    {feedback && <p className="control-feedback" role="status">{maskedText(feedback)}</p>}

    {gameDraft && <section className="module-panel glass-surface" aria-labelledby="add-game-title">
      <h2 id="add-game-title">Adicionar jogo</h2>
      <form className="device-settings" onSubmit={e => {
        e.preventDefault();
        void saveGame(gameDraft);
      }}>
        <label>Nome do jogo
          <input autoFocus required value={gameDraft.name} disabled={busy} onChange={e => setGameDraft({ ...gameDraft, name: e.target.value })} />
        </label>
        <SensitiveInput kind="path" label="Arquivo do jogo" required value={gameDraft.path} disabled={busy}
          placeholder="Caminho do arquivo ou atalho" onChange={path => setGameDraft({ ...gameDraft, path })} />
        <details>
          <summary>Opções de inicialização</summary>
          <SensitiveInput kind="secret" label="Argumentos" value={gameDraft.args} disabled={busy}
            onChange={args => setGameDraft({ ...gameDraft, args })} />
        </details>
        <div className="device-actions">
          <button className="ui-button ui-button-primary" type="submit" disabled={busy || !gameDraft.name.trim() || !gameDraft.path.trim()}>Salvar jogo</button>
          <button className="ui-button" type="button" disabled={busy} onClick={() => setGameDraft(null)}>Cancelar</button>
        </div>
      </form>
    </section>}

    {!native && <p className="module-note">Abra o aplicativo desktop para carregar sua biblioteca.</p>}
    {native && !windowsDesktop && <p className="module-note">A detecção da Steam, Epic Games e Xbox é voltada ao Windows. O cadastro por caminho aceita .exe, .lnk e .url. A abertura depende da compatibilidade do arquivo com o sistema.</p>}
    {native && !catalog && busy && <div>
      <p className="control-feedback motion-loading" role="status">Buscando jogos instalados…</p>
      <div className="games-loading" aria-hidden="true"><span className="motion-skeleton" /><span className="motion-skeleton" /><span className="motion-skeleton" /></div>
    </div>}

    {lastGame && !query.trim() && !favoritesOnly && (
      <section className="glass-surface resume-card" aria-labelledby="resume-title">
        <GameArtwork key={lastGame.id} game={lastGame} compact />
        <div className="resume-info">
          <span>Jogar de novo</span>
          <h2 id="resume-title"><PrivateText value={lastGame.name} /></h2>
          <p>{sourceLabels[lastGame.source]}</p>
        </div>
        <button type="button" className="ui-button ui-button-primary" disabled={busy}
          aria-label={'Jogar de novo: ' + maskedText(lastGame.name)} onClick={() => void play(lastGame)}>Jogar</button>
      </section>
    )}

    {catalog && catalog.games.length > 0 && <>
      <div className="games-toolbar">
        <input className="search-input" aria-label="Buscar na biblioteca" type="search" placeholder="Buscar na biblioteca…"
          value={query} onChange={e => setQuery(e.target.value)} />
        <div className="segmented-control glass-surface library-filters" role="group" aria-label="Filtros da biblioteca"
          data-favorites={favoritesOnly || undefined}>
          <button type="button"
            aria-pressed={!favoritesOnly} onClick={() => setFavoritesOnly(false)}>Todos ({catalog.games.length})</button>
          <button type="button"
            aria-pressed={favoritesOnly} onClick={() => setFavoritesOnly(true)}>Favoritos ({favoriteCount})</button>
        </div>
      </div>

      {filtered.length === 0 && <p className="control-feedback" role="status">
        {favoritesOnly && favoriteCount === 0 ? 'Use a estrela ao lado de um jogo para adicioná-lo aos favoritos.' : 'Nenhum jogo corresponde à busca.'}
      </p>}

      <div className="games-list" ref={gamesList}>
        {filtered.map(game => (
          <article key={game.id} data-motion-key={motionKeys.get(game.id)} className="glass-surface game-tile">
            <div className="game-tile-cover">
              <GameArtwork game={game} />
              <button type="button" className={'fav-btn' + (game.favorite ? ' active' : '')}
                aria-label={'Favorito: ' + maskedText(game.name)} aria-pressed={game.favorite}
                title={game.favorite ? 'Remover dos favoritos' : 'Adicionar aos favoritos'}
                disabled={busy} onClick={() => void favorite(game)}>{game.favorite ? '★' : '☆'}</button>
            </div>
            <div className="game-tile-body">
              <h2><PrivateText value={game.name} /></h2>
              <span className="source-tag">{sourceLabels[game.source]}</span>
              <div className="game-row-actions">
                <button type="button" className="ui-button ui-button-primary" aria-label={'Jogar ' + maskedText(game.name)}
                  disabled={busy} onClick={() => void play(game)}>Jogar</button>
                {managingFolders && game.source === 'manual' && (
                  <button type="button" className="icon-button ui-button-danger" aria-label={'Remover atalho: ' + maskedText(game.name)} disabled={busy}
                    onClick={() => void runAction(async () => {
                      await removeCustomGame(game.id);
                      setCatalog(await readGamesCatalog());
                    })}>×</button>
                )}
              </div>
            </div>
          </article>
        ))}
      </div>
    </>}

    {native && catalog && catalog.games.length === 0 && <section className="module-empty">
      <h2>Nenhum jogo encontrado</h2>
      <p>Use Adicionar jogo para incluir um jogo deste computador.</p>
    </section>}

    {native && <div className="library-footer">
      <button type="button" className="text-link" aria-expanded={managingFolders} aria-controls="library-settings"
        onClick={() => setManagingFolders(!managingFolders)}>Pastas e atalhos</button>
    </div>}

    {managingFolders && <section id="library-settings" className="module-panel glass-surface" aria-labelledby="library-settings-title">
      <h2 id="library-settings-title">Pastas e atalhos</h2>
      <form className="device-settings" onSubmit={e => {
        e.preventDefault();
        void runAction(async () => {
          await addScanFolder(folderInput);
          setFolderInput('');
          setCatalog(await readGamesCatalog());
          setFeedback('Pasta adicionada à biblioteca.');
        });
      }}>
        <div className="inline-input">
          <SensitiveInput kind="path" label="Pasta de jogos" value={folderInput} disabled={busy} onChange={setFolderInput} />
          {windowsDesktop && <button className="ui-button" type="button" disabled={busy} onClick={() => void browseFolder()}>Procurar…</button>}
        </div>
        <div className="device-actions">
          <button className="ui-button ui-button-primary" type="submit" disabled={busy || !folderInput.trim()}>Adicionar pasta</button>
          <button className="ui-button" type="button" disabled={busy || gameDraft !== null}
            onClick={() => setGameDraft({ ...emptyGame })}>Adicionar jogo por caminho</button>
        </div>
      </form>
      {!!catalog?.scanFolders.length && <div className="folder-list">
        {catalog.scanFolders.map(folder => <div key={folder} className="folder-chip">
          <SensitiveValue kind="path" label="Pasta de jogos" value={folder} />
          <button className="ui-button" type="button" disabled={busy} aria-label="Remover pasta"
            onClick={() => void runAction(async () => {
              await removeScanFolder(folder);
              setCatalog(await readGamesCatalog());
            })}>×</button>
        </div>)}
      </div>}
    </section>}
  </div>;
}
