import { useLayoutEffect, useRef } from 'react';
import { useMotionSettings } from './MotionProvider';

// Reposition only a bounded set of visible, keyed cards. Layout is read once per change.
export function useListMotion<T>(items: readonly T[]) {
  const list = useRef<HTMLDivElement>(null);
  const previous = useRef(new Map<string, { x: number; y: number }>());
  const animations = useRef<Animation[]>([]);
  const { mode } = useMotionSettings();

  useLayoutEffect(() => {
    const grid = list.current;
    if (!grid) return;
    const current = new Map<string, { x: number; y: number }>();
    const bounds = grid.closest('.app-content')?.getBoundingClientRect();
    const candidates: { node: HTMLElement; id: string; x: number; y: number }[] = [];
    for (const child of grid.children) {
      if (!(child instanceof HTMLElement) || !child.dataset.motionKey) continue;
      const rect = child.getBoundingClientRect();
      if (bounds && (rect.bottom < bounds.top || rect.top > bounds.bottom)) continue;
      const id = child.dataset.motionKey;
      const point = { x: child.offsetLeft, y: child.offsetTop };
      current.set(id, point);
      candidates.push({ node: child, id, ...point });
      if (candidates.length === 16) break;
    }
    if (mode !== 'reduced' && mode !== 'off' && previous.current.size && typeof grid.animate === 'function') {
      const style = getComputedStyle(grid);
      const raw = style.getPropertyValue('--motion-normal').trim();
      const duration = Number.parseFloat(raw);
      if (duration > 0) {
        const easing = style.getPropertyValue('--ease-enter').trim();
        for (const { node, id, x, y } of candidates) {
          const prior = previous.current.get(id);
          if (!prior || (prior.x === x && prior.y === y)) continue;
          animations.current.push(node.animate([
            { transform: `translate(${prior.x - x}px, ${prior.y - y}px)` },
            { transform: 'translate(0, 0)' },
          ], { duration, easing }));
        }
      }
    }
    previous.current = current;
    return () => {
      for (const animation of animations.current) animation.cancel();
      animations.current = [];
    };
  }, [items, mode]);

  return list;
}
