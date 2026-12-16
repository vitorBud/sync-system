import { useEffect, useRef, useState } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { readEpicGameCover, type GameEntry } from './api';

export function GameArtwork({ game, compact = false }: { game: GameEntry; compact?: boolean }) {
  const frame = useRef<HTMLDivElement>(null);
  const [load, setLoad] = useState(false);
  const [epicUrl, setEpicUrl] = useState<string | null>(null);
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const cover = game.cover;

  useEffect(() => {
    const element = frame.current;
    if (load || cover?.kind !== 'epic' || !element) return;
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) {
        setLoad(true);
        observer.disconnect();
      }
    }, { rootMargin: '160px' });
    observer.observe(element);
    return () => observer.disconnect();
  }, [cover, load]);

  useEffect(() => {
    if (!load || cover?.kind !== 'epic') return;
    let active = true;
    void readEpicGameCover(cover.title, cover.namespace).then(url => {
      if (active) setEpicUrl(url);
    });
    return () => { active = false; };
  }, [cover, load]);

  const url = cover?.kind === 'image' ? cover.url : cover?.kind === 'epic' ? epicUrl : null;
  const initials = maskedText(game.name).trim().split(/\s+/).filter(Boolean).slice(0, 2).map(word => Array.from(word)[0]).join('');

  return (
    <div ref={frame} className={'game-artwork' + (compact ? ' game-artwork-compact' : '')} data-source={game.source} aria-hidden="true">
      <span className="game-artwork-initials">{initials}</span>
      {url && url !== failedUrl && (
        <img src={url} alt="" loading="lazy" decoding="async" referrerPolicy="no-referrer"
          onError={() => setFailedUrl(url)} />
      )}
    </div>
  );
}
