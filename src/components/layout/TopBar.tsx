import { useEffect, useState, type FormEvent } from 'react';
import { hideSensitiveValues } from '../../design-system/privacy/visibility';
import { closeWindow, macTitlebar, minimizeWindow, native, readMaximized, toggleMaximizeWindow } from '../../platform/window';
import { Icon } from './Icon';

export function TopBar({ title, showSearch, query, onQueryChange, onSearch, onError, onHome }: {
  title: string | undefined;
  showSearch: boolean;
  query: string;
  onQueryChange: (query: string) => void;
  onSearch: (event: FormEvent<HTMLFormElement>) => void;
  onError: (message: string) => void;
  /** Ausente na própria Visão Geral. */
  onHome?: () => void;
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

  useEffect(() => {
    document.documentElement.toggleAttribute('data-window-expanded', maximized);
    return () => document.documentElement.removeAttribute('data-window-expanded');
  }, [maximized]);

  function run(action: () => Promise<void>, errorMessage: string) {
    onError('');
    void action().catch(() => onError(errorMessage));
  }

  const maximizeLabel = maximized ? 'Restaurar janela' : 'Maximizar janela';

  return <header className="topbar">
    <div className="topbar-trail">
      {onHome ? <><button className="icon-button" type="button" aria-label="Ir para a Visão Geral" title="Visão Geral" onClick={onHome}><Icon name="overview" /></button>
        <span className="topbar-separator" aria-hidden="true" /></> : <Icon name="overview" />}
      <span>{title}</span>
    </div>

    <div className="topbar-tools">
      {showSearch && <form className="topbar-search glass-surface" role="search" onSubmit={onSearch}>
        <Icon name="search" />
        <input type="search" aria-label="Buscar jogo ou guia" placeholder="Buscar jogo ou guia…"
          value={query} onChange={event => onQueryChange(event.target.value)} />
      </form>}

      {native && <div className="window-actions" role="group" aria-label="Controles da janela">
        {!macTitlebar && <button className="icon-button" type="button" aria-label="Minimizar" title="Minimizar"
          onClick={() => { hideSensitiveValues(); run(minimizeWindow, 'Não foi possível minimizar a janela.'); }}><Icon name="minimize" /></button>}
        <button className="icon-button" type="button" aria-label={maximizeLabel} title={maximizeLabel}
          onClick={() => run(toggleMaximizeWindow, 'Não foi possível alterar o tamanho da janela.')}>
          <Icon name={maximized ? 'restore' : 'maximize'} />
        </button>
        <button className="icon-button window-close" type="button" aria-label="Sair" title="Sair"
          onClick={() => run(closeWindow, 'Não foi possível sair.')}><Icon name={macTitlebar ? 'quit' : 'close'} /></button>
      </div>}
    </div>
  </header>;
}
