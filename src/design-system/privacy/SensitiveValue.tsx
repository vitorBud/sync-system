import { useEffect, useId, useLayoutEffect, useRef, useState, useSyncExternalStore, type ComponentPropsWithoutRef, type ReactNode } from 'react';
import { Icon } from '../../components/layout/Icon';
import { sensitiveRevision, subscribeSensitive, watchSessionLock } from './visibility';
import './sensitive.css';

const masks = {
  ipv4: '•••.•••.•••.•••', ipv6: '••••:••••:••••', endpoint: '••••••••:•••••',
  mac: '••:••:••:••:••:••', rustdesk: '••• ••• •••', pairing: '•••• ••••',
  identifier: '••••••••••••', secret: '••••••••••••', path: '••••••••••', name: '••••••••',
};
type Presentation = { kind: keyof typeof masks; label: string; mask?: string; className?: string };

function RevealButton({ label, revealed, busy, onClick }: {
  label: string; revealed: boolean; busy?: boolean; onClick: () => void;
}) {
  const action = revealed ? 'Ocultar informação' : 'Mostrar informação';
  return <button type="button" className="sensitive-toggle" aria-pressed={revealed}
    aria-label={`${action}: ${label}`} title={action} aria-busy={busy || undefined} onClick={onClick}>
    <Icon name={revealed ? 'eye' : 'eyeOff'} />
  </button>;
}

type Source = { value: string; load?: never } | { value?: never; load: () => Promise<string> };

export function SensitiveValue({ kind, label, mask = masks[kind], className, value, load, format, onReveal, onReadError }:
  Presentation & Source & { format?: (value: string) => ReactNode; onReveal?: (value: string) => void; onReadError?: () => void }) {
  const revision = useSyncExternalStore(subscribeSensitive, sensitiveRevision);
  const [display, setDisplay] = useState<{ revision: number; source?: string; value?: string }>();
  const request = useRef(0);
  useLayoutEffect(() => () => { request.current += 1; }, []);
  const current = display?.revision === revision && display.source === value ? display : undefined;
  const revealed = current?.value !== undefined;
  useEffect(() => { if (revealed) return watchSessionLock(); }, [revealed]);
  async function toggle() {
    const id = ++request.current;
    if (current) { setDisplay(undefined); return; }
    if (!load) {
      setDisplay({ revision, source: value, value });
      onReveal?.(value);
      return;
    }
    setDisplay({ revision });
    try {
      const result = await load();
      if (request.current !== id || sensitiveRevision() !== revision) return;
      setDisplay({ revision, value: result });
      onReveal?.(result);
    } catch {
      if (request.current !== id || sensitiveRevision() !== revision) return;
      setDisplay(undefined);
      onReadError?.();
    }
  }
  return <span className={'sensitive-value' + (className ? ' ' + className : '')}>
    {revealed ? <span className="sensitive-revealed">{format ? format(current.value!) : current.value}</span> :
      <span><span aria-hidden="true" className="sensitive-mask">{mask}</span><span className="sensitive-sr-only">Informação oculta</span></span>}
    <RevealButton label={label} revealed={revealed} busy={!!current && !revealed} onClick={() => void toggle()} />
  </span>;
}

export function SensitiveInput({ kind, label, mask = masks[kind], className, value, onChange, ...input }:
  Presentation & Omit<ComponentPropsWithoutRef<'input'>, 'type' | 'value' | 'onChange'> &
  { value: string; onChange: (value: string) => void }) {
  const id = useId();
  const revision = useSyncExternalStore(subscribeSensitive, sensitiveRevision);
  const [shownAt, setShownAt] = useState<number>();
  const field = useRef<HTMLInputElement>(null);
  const revealed = shownAt === revision;
  useEffect(() => { if (revealed) return watchSessionLock(); }, [revealed]);
  return <div className={'sensitive-field' + (className ? ' ' + className : '')}>
    <label htmlFor={input.id ?? id}>{label}</label>
    <div className="sensitive-field-control">
      <input {...input} id={input.id ?? id} ref={field} type="text" autoComplete="off" spellCheck={false}
        required={revealed && input.required} readOnly={!revealed} value={revealed ? value : ''}
        tabIndex={revealed ? input.tabIndex : -1}
        placeholder={revealed ? input.placeholder : mask} onChange={event => onChange(event.target.value)} />
      <RevealButton label={label} revealed={revealed} onClick={() => {
        setShownAt(revealed ? undefined : revision);
        if (!revealed) field.current?.focus();
      }} />
    </div>
  </div>;
}
