import { useEffect, useState, type FormEvent } from 'react';
import { closeWindow, dragWindow, minimizeWindow, native, readMaximized, toggleMaximizeWindow } from '../../platform/window';
import { Icon } from './Icon';

export function TopBar({ title, showSearch, query, onQueryChange, onSearch, onError }: {
  title: string | undefined;
  showSearch: boolean;
  query: string;
  onQueryChange: (query: string) => void;
  onSearch: (event: FormEvent<HTMLFormElement>) => void;
  onError: (message: string) => void;
}) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!native) return;
    let timer: number | undefined;
    let active = true;
    const refresh = () => {
      void readMaximized().then(value => { if (active) setMaximized(value); }).catch(() => {});
    };
    const onResize = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(refresh, 100);
    };
    refresh();
    window.addEventListener('resize', onResize);
    return () => {
      active = false;
      window.clearTimeout(timer);
      window.removeEventListener('resize', onResize);
    };
  }, []);

  function run(action: () => Promise<void>, errorMessage: string) {
    onError('');
    void action().catch(() => onError(errorMessage));
  }

  const maximizeLabel = maximized ? 'Restaurar janela' : 'Maximizar janela';

  return <header className="topbar">
    <div className="topbar-title" onPointerDown={event => {
      if (native && event.button === 0) run(dragWindow, 'Não foi possível mover a janela.');
    }}>
      {native && <Icon name="grip" />}
      <span>{title}</span>
    </div>

    {showSearch && <form className="topbar-search" role="search" onSubmit={onSearch}>
      <Icon name="search" />
      <input type="search" aria-label="Buscar jogo ou guia" placeholder="Buscar jogo ou guia…"
        value={query} onChange={event => onQueryChange(event.target.value)} />
    </form>}

    {native && <div className="window-actions" role="group" aria-label="Controles da janela">
      <button className="icon-button" type="button" aria-label="Minimizar" title="Minimizar"
        onClick={() => run(minimizeWindow, 'Não foi possível minimizar a janela.')}><Icon name="minimize" /></button>
      <button className="icon-button" type="button" aria-label={maximizeLabel} title={maximizeLabel}
        onClick={() => run(toggleMaximizeWindow, 'Não foi possível alterar o tamanho da janela.')}>
        <Icon name={maximized ? 'restore' : 'maximize'} />
      </button>
      <button className="icon-button window-close" type="button" aria-label="Sair" title="Sair"
        onClick={() => run(closeWindow, 'Não foi possível sair.')}><Icon name="close" /></button>
    </div>}
  </header>;
}
