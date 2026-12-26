import type { Spot } from './api.ts';

export type Tile = { index: number; x: number; y: number; width: number; height: number };

/** Divide o retângulo em áreas proporcionais, o mais perto possível de quadrados. */
export function squarify(items: readonly { index: number; bytes: number }[], width: number, height: number): Tile[] {
  const sorted = items.filter(item => item.bytes > 0).sort((a, b) => b.bytes - a.bytes);
  const total = sorted.reduce((sum, item) => sum + item.bytes, 0);
  if (!total || width <= 0 || height <= 0) return [];
  const scale = width * height / total;
  const tiles: Tile[] = [];
  let [x, y, w, h] = [0, 0, width, height];
  let start = 0;
  while (start < sorted.length) {
    const side = Math.min(w, h);
    let end = start;
    let area = 0;
    let worst = Infinity;
    const largest = sorted[start].bytes * scale;
    while (end < sorted.length) {
      const next = sorted[end].bytes * scale;
      const sum = area + next;
      const ratio = Math.max(side * side * largest / (sum * sum), sum * sum / (side * side * next));
      if (ratio > worst) break;
      worst = ratio;
      area = sum;
      end++;
    }
    const thickness = side > 0 ? area / side : 0;
    let offset = 0;
    for (const item of sorted.slice(start, end)) {
      const length = area > 0 ? item.bytes * scale / area * side : 0;
      tiles.push(w >= h ? { index: item.index, x, y: y + offset, width: thickness, height: length }
        : { index: item.index, x: x + offset, y, width: length, height: thickness });
      offset += length;
    }
    if (w >= h) { x += thickness; w = Math.max(0, w - thickness); } else { y += thickness; h = Math.max(0, h - thickness); }
    start = end;
  }
  return tiles;
}

/** O que há dentro de uma pasta do mapa. O que sobra, com arquivos soltos e pastas pequenas, vem com índice -1. */
export function inside(map: readonly Spot[], parent: number, most = 24) {
  const all = map.flatMap((spot, index) => spot.parent === parent ? [{ index, bytes: spot.bytes }] : []).sort((a, b) => b.bytes - a.bytes);
  const shown = all.slice(0, most);
  const rest = (map[parent]?.bytes ?? 0) - shown.reduce((sum, item) => sum + item.bytes, 0);
  return rest > 0 ? [...shown, { index: -1, bytes: rest }] : shown;
}

/** Da pasta autorizada até esta. */
export function trail(map: readonly Spot[], index: number) {
  const path: number[] = [];
  for (let at: number | null = index; at !== null && map[at] && path.length < 32; at = map[at].parent) path.unshift(at);
  return path;
}
