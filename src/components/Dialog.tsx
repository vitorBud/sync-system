import { useEffect, useId, useRef, type ReactNode } from 'react';

export function Dialog({ title, description, busy, onCancel, children, className }: {
  title: string;
  description?: string;
  busy?: boolean;
  onCancel: () => void;
  children: ReactNode;
  className?: string;
}) {
  const titleId = useId();
  const descriptionId = useId();
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);

  return <dialog ref={ref} className={'ui-panel glass-surface glass-floating sync-dialog' + (className ? ' ' + className : '')} aria-labelledby={titleId}
    aria-describedby={description ? descriptionId : undefined}
    onCancel={event => { event.preventDefault(); if (!busy) onCancel(); }}>
    <h2 id={titleId}>{title}</h2>
    {description && <p className="sync-dialog-description" id={descriptionId}>{description}</p>}
    {children}
  </dialog>;
}
