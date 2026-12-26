import { useEffect, useRef, useState } from 'react';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { readEpicGameCover, type Title } from './api';
import { sourcesOf } from './text';

/** Sem capa, mostra as iniciais sobre a cor da plataforma. */
export function GameArtwork({ game, compact = false }: { game: Title; compact?: boolean }) {
  const frame = useRef<HTMLDivElement>(null);
  const [load, setLoad] = useState(false);
  const [epicUrl, setEpicUrl] = useState<string | null>(null);
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const { cover } = game;
  // A lista é refeita a cada leitura. Só uma capa diferente deve buscar de novo.
  const [name, namespace] = cover?.kind === 'epic' ? [cover.title, cover.namespace] : [];

  useEffect(() => {
    const element = frame.current;
    if (load || namespace === undefined || !element) return;
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) {
        setLoad(true);
        observer.disconnect();
      }
    }, { rootMargin: '160px' });
    observer.observe(element);
    return () => observer.disconnect();
  }, [namespace, load]);

  useEffect(() => {
    if (!load || name === undefined || namespace === undefined) return;
    let active = true;
    void readEpicGameCover(name, namespace).then(url => { if (active) setEpicUrl(url); });
    return () => { active = false; };
  }, [name, namespace, load]);

  const url = cover?.kind === 'image' ? cover.url : cover?.kind === 'epic' ? epicUrl : null;
  const initials = maskedText(game.name).trim().split(/\s+/).filter(Boolean).slice(0, 2).map(word => Array.from(word)[0]).join('');

  return <div ref={frame} className={'game-artwork' + (compact ? ' game-artwork-compact' : '')} data-source={sourcesOf(game)[0]} aria-hidden="true">
    <span className="game-artwork-initials">{initials}</span>
    {url && url !== failedUrl && <img src={url} alt="" loading="lazy" decoding="async" referrerPolicy="no-referrer" onError={() => setFailedUrl(url)} />}
  </div>;
}
