import { useLayoutEffect, useRef, type RefObject } from 'react';

/** O navegador já segura a posição. O WKWebView do macOS ainda não. */
const automatic = typeof CSS !== 'undefined' && CSS.supports('overflow-anchor', 'auto');

function scroller(list: HTMLElement | null) {
  for (let parent = list?.parentElement; parent; parent = parent.parentElement) {
    if (parent.scrollHeight > parent.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(parent).overflowY)) return parent;
  }
}

/**
 * Mantém na mesma altura o item que a pessoa está vendo quando uma atualização acrescenta itens
 * acima dele. Chame a função devolvida antes de trocar os dados. Os itens usam `data-steady`.
 */
export function useSteadyScroll(list: RefObject<HTMLElement | null>) {
  const held = useRef<{ key: string; top: number }>(undefined);

  useLayoutEffect(() => {
    const saved = held.current;
    held.current = undefined;
    const viewport = scroller(list.current);
    if (!saved || !viewport) return;
    const item = list.current?.querySelector(`[data-steady="${CSS.escape(saved.key)}"]`);
    if (item) viewport.scrollTop += item.getBoundingClientRect().top - saved.top;
  });

  return function hold() {
    const viewport = scroller(list.current);
    if (automatic || !viewport) return;
    const start = viewport.getBoundingClientRect().top;
    const items = [...list.current?.querySelectorAll<HTMLElement>('[data-steady]') ?? []].filter(item => item.offsetParent);
    // Com o começo da lista à vista, os itens novos podem aparecer normalmente.
    if (!items.length || items[0].getBoundingClientRect().top >= start) return;
    const visible = items.find(item => item.getBoundingClientRect().bottom > start);
    if (visible) held.current = { key: visible.dataset.steady ?? '', top: visible.getBoundingClientRect().top };
  };
}
