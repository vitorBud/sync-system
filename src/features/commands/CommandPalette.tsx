import { useId, useMemo, useState, type KeyboardEvent } from 'react';
import { Dialog } from '../../components/Dialog';
import { Icon, type IconName } from '../../components/layout/Icon';
import { macTitlebar } from '../../platform/window';
import { rankCommands, type Command } from './commands';
import './commands.css';

export type PaletteCommand = Command & { icon: IconName };

/** Central de comandos: um campo com lista de opções (combobox), navegável por teclado. */
export function CommandPalette({ commands, extra, onClose }: {
  commands: readonly PaletteCommand[];
  /** Comandos que dependem do texto digitado, como "Buscar jogos por …". */
  extra: (query: string) => PaletteCommand[];
  onClose: () => void;
}) {
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const listId = useId();
  const optionId = (index: number) => `${listId}-option-${index}`;

  const results = useMemo(() => {
    const ranked = rankCommands(commands, query) as PaletteCommand[];
    return query.trim() ? [...ranked, ...extra(query.trim())] : ranked;
  }, [commands, extra, query]);
  const current = Math.min(active, Math.max(results.length - 1, 0));

  return <Dialog title="Central de comandos" className="command-palette" onCancel={onClose}>
    {close => {
      const choose = (command: PaletteCommand | undefined) => {
        if (command) close(() => { onClose(); command.run(); });
      };
      const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === 'Enter') {
          event.preventDefault();
          choose(results[current]);
          return;
        }
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp' || !results.length) return;
        event.preventDefault();
        const last = results.length - 1;
        const next = event.key === 'ArrowDown' ? (current >= last ? 0 : current + 1) : (current <= 0 ? last : current - 1);
        setActive(next);
        requestAnimationFrame(() => document.getElementById(optionId(next))?.scrollIntoView({ block: 'nearest' }));
      };
      let group = '';
      return <>
        <div className="command-palette-field">
          <Icon name="search" />
          <input autoFocus type="text" role="combobox" aria-label="Buscar comando" placeholder="Buscar módulo, computador ou ação…"
            aria-expanded="true" aria-controls={listId} aria-autocomplete="list"
            aria-activedescendant={results.length ? optionId(current) : undefined}
            value={query} onChange={event => { setQuery(event.target.value); setActive(0); }} onKeyDown={onKeyDown}
            spellCheck={false} autoComplete="off" />
          <kbd aria-hidden="true">Esc</kbd>
        </div>
        <ul className="command-palette-list" id={listId} role="listbox" aria-label="Comandos">
          {results.map((command, index) => {
            const heading = command.group !== group ? (group = command.group) : null;
            return <li key={command.id} role="presentation">
              {heading && <span className="command-palette-group" aria-hidden="true">{heading}</span>}
              <div id={optionId(index)} role="option" aria-selected={index === current} className="command-palette-option"
                onPointerMove={() => { if (index !== current) setActive(index); }}
                onClick={() => choose(command)}>
                <Icon name={command.icon} />
                <span>{command.label}</span>
                {command.hint && <small>{command.hint}</small>}
              </div>
            </li>;
          })}
        </ul>
        {!results.length && <p className="command-palette-empty" role="status">Nenhum comando encontrado.</p>}
        <p className="command-palette-foot" aria-hidden="true">
          <span><kbd>↑</kbd><kbd>↓</kbd> navegar</span><span><kbd>Enter</kbd> abrir</span>
          <span><kbd>{macTitlebar ? '⌘' : 'Ctrl'}</kbd><kbd>K</kbd> central</span>
        </p>
      </>;
    }}
  </Dialog>;
}
