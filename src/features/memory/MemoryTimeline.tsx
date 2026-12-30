import { useEffect, useId, useLayoutEffect, useRef, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import { timelineWheelStep } from './timelineWheel';

export function MemoryCurve() {
  const gradient = useId();
  return <svg className="memory-curve" viewBox="0 0 1120 300" preserveAspectRatio="none" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id={gradient}>
        <stop stopColor="#90bffc" stopOpacity="0" />
        <stop offset=".2" stopColor="#90bffc" stopOpacity=".65" />
        <stop offset=".48" stopColor="#b6a7f1" stopOpacity=".28" />
        <stop offset=".76" stopColor="#d7dbe4" stopOpacity=".66" />
        <stop offset="1" stopColor="#a596de" stopOpacity="0" />
      </linearGradient>
    </defs>
    <path d="M-45 101C113 38 161 237 379 237S609 79 786 83 936 190 1165 142" fill="none"
      stroke={`url(#${gradient})`} strokeWidth="1.2" vectorEffect="non-scaling-stroke" />
  </svg>;
}

const anchorHeights = [55, 41, 60, 46];
const anchorHeight = (index: number) => anchorHeights[index % anchorHeights.length];

function trackPath(count: number) {
  let path = 'M 0 67 C 18 67 29 55 50 55';
  for (let index = 1; index < count; index++) {
    const x = 50 + 100 * index;
    path += ` C ${x - 55} ${anchorHeight(index - 1)} ${x - 45} ${anchorHeight(index)} ${x} ${anchorHeight(index)}`;
  }
  const end = count % 2 === 0 ? 36 : 66;
  return path + ` C ${count * 100 - 30} ${anchorHeight(count - 1)} ${count * 100 - 18} ${end} ${count * 100} ${end}`;
}

function scrollTrack(event: KeyboardEvent<HTMLDivElement>) {
  if (event.target !== event.currentTarget) return;
  const scroll = event.currentTarget;
  switch (event.key) {
    case 'ArrowLeft': scroll.scrollBy({ left: -180 }); break;
    case 'ArrowRight': scroll.scrollBy({ left: 180 }); break;
    case 'Home': scroll.scrollLeft = 0; break;
    case 'End': scroll.scrollLeft = scroll.scrollWidth; break;
    default: return;
  }
  event.preventDefault();
}

export function MemoryTimeline({ items }: { items: { key: string; content: ReactNode }[] }) {
  const gradient = useId();
  const container = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const anchor = useRef<{ key: string; fraction: number } | null>(null);
  const style = { '--memory-columns': items.length } as CSSProperties;

  function rememberPosition() {
    const scroll = container.current;
    const stride = (track.current?.clientWidth ?? 0) / items.length;
    if (!scroll || !stride) return;
    const position = scroll.scrollLeft / stride;
    const index = Math.floor(position);
    const first = items[index];
    anchor.current = first && scroll.scrollLeft > 1 ? { key: first.key, fraction: position - index } : null;
  }

  useLayoutEffect(() => {
    const saved = anchor.current;
    const scroll = container.current;
    const stride = (track.current?.clientWidth ?? 0) / items.length;
    if (!saved || !scroll || !stride) return;
    const index = items.findIndex(item => item.key === saved.key);
    if (index >= 0) scroll.scrollLeft = (index + saved.fraction) * stride;
    else anchor.current = null;
  }, [items]);

  useEffect(() => {
    const scroll = container.current;
    if (!scroll) return;
    function turn(event: WheelEvent) {
      const step = timelineWheelStep(event, scroll!, scroll!.closest('.app-content'));
      if (!step) return;
      event.preventDefault();
      scroll!.scrollLeft += step;
    }
    // O React registra onWheel como passivo, e aí o preventDefault não vale.
    scroll.addEventListener('wheel', turn, { passive: false });
    return () => scroll.removeEventListener('wheel', turn);
  }, []);

  return <div className="memory-track-scroll" ref={container} role="region" aria-label="Timeline horizontal" tabIndex={0}
    onScroll={rememberPosition} onKeyDown={scrollTrack}>
    <div className="memory-track" ref={track} style={style}>
      <ol className="memory-track-records">{items.map((item, index) => <li key={item.key} className="memory-track-stop"
        style={{ '--anchor-height': anchorHeight(index) + '%' } as CSSProperties}>
        <span className="memory-anchor" aria-hidden="true" />
        {item.content}
      </li>)}</ol>
      <svg viewBox={`0 0 ${items.length * 100} 100`} preserveAspectRatio="none" className="memory-track-path"
        aria-hidden="true" focusable="false">
        <defs>
          <linearGradient id={gradient}>
            <stop stopColor="#90bffc" stopOpacity=".22" />
            <stop offset=".2" stopColor="#90bffc" />
            <stop offset=".7" stopColor="#b6a7f1" />
            <stop offset="1" stopColor="#a596de" stopOpacity=".22" />
          </linearGradient>
        </defs>
        <path d={trackPath(items.length)} fill="none" stroke={`url(#${gradient})`} strokeWidth="1.25"
          vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  </div>;
}
