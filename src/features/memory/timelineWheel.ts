type Wheel = Pick<WheelEvent, 'deltaX' | 'deltaY' | 'shiftKey' | 'ctrlKey' | 'metaKey'>;
type Track = Pick<HTMLElement, 'scrollLeft' | 'scrollWidth' | 'clientWidth'>;
type Page = Pick<HTMLElement, 'scrollTop' | 'scrollHeight' | 'clientHeight'>;

/**
 * Quanto a Timeline anda para o lado quando a pessoa gira a roda do mouse sobre ela. Zero deixa o
 * gesto com o navegador. Para baixo, a página termina antes; para cima, a Timeline volta antes.
 */
export function timelineWheelStep(wheel: Wheel, track: Track, page?: Page | null) {
  if (wheel.ctrlKey || wheel.metaKey || wheel.shiftKey || Math.abs(wheel.deltaY) <= Math.abs(wheel.deltaX)) return 0;
  if (wheel.deltaY < 0) return track.scrollLeft > 1 ? wheel.deltaY : 0;
  if (page && page.scrollTop + page.clientHeight < page.scrollHeight - 1) return 0;
  return track.scrollLeft + track.clientWidth < track.scrollWidth - 1 ? wheel.deltaY : 0;
}
