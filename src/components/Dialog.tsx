import { createContext, useContext, useId, useLayoutEffect, useRef, type ComponentPropsWithoutRef, type ReactNode } from 'react';
import { hideSensitiveValues } from '../design-system/privacy/visibility';

export type CloseDialog = (after?: () => void) => void;
const Dismiss = createContext<CloseDialog | null>(null);

export function Dialog({ title, description, busy, onCancel, children, className, animateDismiss = true }: {
  title: ReactNode;
  description?: string;
  busy?: boolean;
  onCancel: () => void;
  children: ReactNode | ((close: CloseDialog) => ReactNode);
  className?: string;
  animateDismiss?: boolean;
}) {
  const titleId = useId();
  const descriptionId = useId();
  const ref = useRef<HTMLDialogElement>(null);
  const finishClose = useRef<(() => void) | undefined>(undefined);
  const timer = useRef<number | undefined>(undefined);

  useLayoutEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => {
      window.clearTimeout(timer.current);
      finishClose.current = undefined;
      if (dialog) {
        delete dialog.dataset.closing;
        dialog.close();
      }
    };
  }, []);

  const dismiss: CloseDialog = (after = onCancel) => {
    const dialog = ref.current;
    if (!dialog?.open || finishClose.current) return;
    hideSensitiveValues();
    if (!animateDismiss) { after(); return; }
    const complete = () => {
      window.clearTimeout(timer.current);
      finishClose.current = undefined;
      dialog.close();
      after();
    };
    const duration = Number.parseFloat(getComputedStyle(dialog).getPropertyValue('--motion-dismiss'));
    if (!(duration > 0) || document.hidden) { complete(); return; }
    finishClose.current = complete;
    dialog.dataset.closing = 'true';
    timer.current = window.setTimeout(complete, duration + 40);
  };

  return <Dismiss.Provider value={dismiss}>
    <dialog ref={ref} className={'ui-panel glass-surface glass-floating sync-dialog' + (className ? ' ' + className : '')}
      aria-labelledby={titleId} aria-describedby={description ? descriptionId : undefined}
      onAnimationEnd={event => {
        if (event.target === event.currentTarget && event.animationName === 'motion-dialog-out') finishClose.current?.();
      }}
      onClickCapture={event => { if (finishClose.current) { event.preventDefault(); event.stopPropagation(); } }}
      onSubmitCapture={event => { if (finishClose.current) { event.preventDefault(); event.stopPropagation(); } }}
      onCancel={event => { event.preventDefault(); if (!busy) dismiss(); }}>
      <h2 id={titleId}>{title}</h2>
      {description && <p className="sync-dialog-description" id={descriptionId}>{description}</p>}
      {typeof children === 'function' ? children(dismiss) : children}
    </dialog>
  </Dismiss.Provider>;
}

export function DialogDismiss(props: Omit<ComponentPropsWithoutRef<'button'>, 'type' | 'onClick'>) {
  const dismiss = useContext(Dismiss);
  return <button {...props} type="button" onClick={() => dismiss?.()} />;
}
