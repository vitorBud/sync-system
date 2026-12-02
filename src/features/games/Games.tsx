import { GameArtwork } from './GameArtwork';
import { useEffect, useMemo, useState } from 'react';
import { native } from '../../platform/window';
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

export function Games({ initialQuery = '', onOpenGuide }: { initialQuery?: string; onOpenGuide?: () => void }) {
  const [catalog, setCatalog] = useState<GamesCatalog | null>(null);
  const [query, setQuery] = useState(initialQuery);
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [busy, setBusy] = useState(false);
  const [managingFolders, setManagingFolders] = useState(false);
  const [feedback, setFeedback] = useState('');
  const [error, setError] = useState('');
  const [gameDraft, setGameDraft] = useState<typeof emptyGame | null>(null);
  const [lastGameId, setLastGameId] = useState(readLastGame);
  const [folderInput, setFolderInput] = useState('');

  useEffect(() => {
    setQuery(initialQuery);
    setFavoritesOnly(false);
  }, [initialQuery]);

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

  return <div className="controls library">
    <header className="library-header">
      <div>
        <h1>Biblioteca de jogos</h1>
        <p>Seus jogos instalados na Steam, Epic Games e Xbox em um só lugar.</p>
      </div>
      <div className="library-actions">
        {onOpenGuide && <button type="button" className="soft-btn" onClick={onOpenGuide}>Como adicionar jogos</button>}
        <button type="button" className="soft-btn" disabled={busy} onClick={() => void runAction(async () => {
          setCatalog(await readGamesCatalog());
        })}>Atualizar biblioteca</button>
        <button type="button" className="play-btn" disabled={!native || busy || gameDraft !== null}
          onClick={() => void addFromPicker()}>Adicionar jogo</button>
      </div>
    </header>

    {error && <p className="control-feedback" role="alert">{error}</p>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}

    {gameDraft && <section className="card device-card" aria-labelledby="add-game-title">
      <h2 id="add-game-title">Adicionar jogo</h2>
      <form className="device-settings" onSubmit={e => {
        e.preventDefault();
        void saveGame(gameDraft);
      }}>
        <label>Nome do jogo
          <input autoFocus required value={gameDraft.name} disabled={busy} onChange={e => setGameDraft({ ...gameDraft, name: e.target.value })} />
        </label>
        <label>Arquivo do jogo
          <input required value={gameDraft.path} disabled={busy} placeholder="Arquivo .exe ou atalho"
            onChange={e => setGameDraft({ ...gameDraft, path: e.target.value })} />
        </label>
        <details>
          <summary>Opções de inicialização</summary>
          <label>Argumentos
            <input value={gameDraft.args} disabled={busy} onChange={e => setGameDraft({ ...gameDraft, args: e.target.value })} />
          </label>
        </details>
        <div className="device-actions">
          <button type="submit" disabled={busy || !gameDraft.name.trim() || !gameDraft.path.trim()}>Salvar jogo</button>
          <button type="button" disabled={busy} onClick={() => setGameDraft(null)}>Cancelar</button>
        </div>
      </form>
    </section>}

    {!native && <p className="control-feedback">Abra o Sync System no Windows para carregar os seus jogos.</p>}
    {native && !catalog && busy && <p className="control-feedback" role="status">Buscando jogos instalados…</p>}

    {lastGame && !query.trim() && !favoritesOnly && (
      <section className="card resume-card" aria-labelledby="resume-title">
        <GameArtwork key={lastGame.id} game={lastGame} compact />
        <div className="resume-info">
          <h2 id="resume-title">Jogar de novo</h2>
          <p>{lastGame.name}</p>
        </div>
        <button type="button" className="play-btn" disabled={busy}
          aria-label={'Jogar de novo: ' + lastGame.name} onClick={() => void play(lastGame)}>Jogar</button>
      </section>
    )}

    {catalog && catalog.games.length > 0 && <>
      <div className="games-toolbar">
        <input className="search-input" aria-label="Buscar na biblioteca" type="search" placeholder="Buscar na biblioteca…"
          value={query} onChange={e => setQuery(e.target.value)} />
        <div className="filter-pills" aria-label="Filtros da biblioteca">
          <button type="button" className={'pill' + (!favoritesOnly ? ' active' : '')}
            aria-pressed={!favoritesOnly} onClick={() => setFavoritesOnly(false)}>Todos ({catalog.games.length})</button>
          <button type="button" className={'pill' + (favoritesOnly ? ' active' : '')}
            aria-pressed={favoritesOnly} onClick={() => setFavoritesOnly(true)}>Favoritos ({favoriteCount})</button>
        </div>
      </div>

      {filtered.length === 0 && <p className="control-feedback" role="status">
        {favoritesOnly && favoriteCount === 0 ? 'Use a estrela ao lado de um jogo para adicioná-lo aos favoritos.' : 'Nenhum jogo corresponde à busca.'}
      </p>}

      <div className="games-list">
        {filtered.map(game => (
          <article key={game.id} className="card game-tile">
            <div className="game-tile-cover">
              <GameArtwork game={game} />
              <button type="button" className={'fav-btn' + (game.favorite ? ' active' : '')}
                aria-label={'Favorito: ' + game.name} aria-pressed={game.favorite}
                title={game.favorite ? 'Remover dos favoritos' : 'Adicionar aos favoritos'}
                disabled={busy} onClick={() => void favorite(game)}>{game.favorite ? '★' : '☆'}</button>
            </div>
            <div className="game-tile-body">
              <h2 title={game.name}>{game.name}</h2>
              <span className="source-tag">{sourceLabels[game.source]}</span>
              <div className="game-row-actions">
                <button type="button" className="play-btn" aria-label={'Jogar ' + game.name}
                  disabled={busy} onClick={() => void play(game)}>Jogar</button>
                {managingFolders && game.source === 'manual' && (
                  <button type="button" className="icon-btn" aria-label={'Remover atalho: ' + game.name} disabled={busy}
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

    {native && catalog && catalog.games.length === 0 && <section className="card device-card">
      <h2>Nenhum jogo encontrado</h2>
      <p>Use Adicionar jogo para escolher um executável ou atalho deste PC.</p>
    </section>}

    {native && <div className="library-footer">
      <button type="button" className="text-link" aria-expanded={managingFolders} aria-controls="library-settings"
        onClick={() => setManagingFolders(!managingFolders)}>Pastas e atalhos</button>
    </div>}

    {managingFolders && <section id="library-settings" className="card device-card" aria-labelledby="library-settings-title">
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
        <label>Pasta de jogos
          <div className="inline-input">
            <input value={folderInput} disabled={busy} onChange={e => setFolderInput(e.target.value)} />
            <button type="button" disabled={busy} onClick={() => void browseFolder()}>Procurar…</button>
          </div>
        </label>
        <div className="device-actions">
          <button type="submit" disabled={busy || !folderInput.trim()}>Adicionar pasta</button>
          <button type="button" disabled={busy || gameDraft !== null}
            onClick={() => setGameDraft({ ...emptyGame })}>Adicionar jogo por caminho</button>
        </div>
      </form>
      {!!catalog?.scanFolders.length && <div className="folder-list">
        {catalog.scanFolders.map(folder => <div key={folder} className="folder-chip">
          <span title={folder}>{folder}</span>
          <button type="button" disabled={busy} aria-label={'Remover pasta: ' + folder}
            onClick={() => void runAction(async () => {
              await removeScanFolder(folder);
              setCatalog(await readGamesCatalog());
            })}>×</button>
        </div>)}
      </div>}
    </section>}
  </div>;
}
