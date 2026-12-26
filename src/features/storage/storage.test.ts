import assert from 'node:assert/strict';
import test from 'node:test';
import type { Drive, Spot, SweptItem } from './api.ts';
import { cleanedText, driveName, growthText, leftovers, leftoversText, nearest, progressText, ranked, reasonText, skippedText } from './text.ts';
import { inside, squarify, trail } from './treemap.ts';

test('as áreas do mapa são proporcionais, cabem no espaço e não se sobrepõem', () => {
  const items = [500, 300, 120, 40, 30, 9, 1, 0].map((bytes, index) => ({ index, bytes }));
  const tiles = squarify(items, 100, 40);
  assert.equal(tiles.length, 7);
  for (const tile of tiles) {
    assert.ok(Math.abs(tile.width * tile.height / 4000 - items[tile.index].bytes / 1000) < 1e-6);
    assert.ok(tile.x >= -1e-6 && tile.y >= -1e-6 && tile.x + tile.width <= 100 + 1e-6 && tile.y + tile.height <= 40 + 1e-6);
  }
  for (const [i, a] of tiles.entries()) for (const b of tiles.slice(i + 1)) {
    const across = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
    const down = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
    assert.ok(across < 1e-6 || down < 1e-6);
  }
  assert.deepEqual(squarify([], 100, 40), []);
  assert.deepEqual(squarify([{ index: 0, bytes: 0 }], 100, 40), []);
});

test('o mapa junta o que não aparece e sabe voltar', () => {
  const map: Spot[] = [{ parent: null, name: '', bytes: 100 }, { parent: 0, name: 'Vídeos', bytes: 60 }, { parent: 1, name: '2024', bytes: 60 }, { parent: 0, name: 'Fotos', bytes: 30 }];
  assert.deepEqual(inside(map, 0), [{ index: 1, bytes: 60 }, { index: 3, bytes: 30 }, { index: -1, bytes: 10 }]);
  assert.deepEqual(inside(map, 0, 1), [{ index: 1, bytes: 60 }, { index: -1, bytes: 40 }]);
  assert.deepEqual(inside(map, 1), [{ index: 2, bytes: 60 }]);
  assert.deepEqual(trail(map, 2), [0, 1, 2]);
});

test('o resultado da limpeza só conta o que saiu do lugar', () => {
  const item = (refused: 'changed' | null, frees = 0) => ({ id: 1, name: 'a', refused, frees });
  assert.deepEqual(cleanedText([item('changed')]), { text: 'Nada foi movido.', error: true });
  assert.equal(cleanedText([item(null, 1024 ** 3)]).text, '1 item foi para a Lixeira. Esvazie a Lixeira para liberar até 1 GiB.');
  const partial = cleanedText([item(null, 0), item(null, 0), item('changed')]);
  assert.equal(partial.text, '2 itens foram para a Lixeira. 1 item ficou onde estava.');
  assert.equal(partial.error, true);
});

test('cada item diz a evidência', () => {
  assert.equal(reasonText({ kind: 'installer', days: 1 }), 'Instalador em Downloads há 1 dia');
  assert.match(reasonText({ kind: 'twin', copies: 3, spare: true }), /^Conteúdo idêntico em 3 arquivos\. Esta cópia/);
  assert.match(reasonText({ kind: 'generated', tool: 'npm', idleDays: 0 }), /mexido há pouco$/);
  assert.equal(nearest({ place: 'Pasta pessoal › Vídeos › 2024' }), '2024');
});

test('o que ficou de fora, o andamento e o crescimento aparecem em texto', () => {
  assert.equal(skippedText({}, 0), '');
  assert.equal(skippedText({ protected: 2, linked: 1 }, 5), 'Ficaram de fora: 2 pastas protegidas, 1 atalho, 5 arquivos só na nuvem.');
  const progress = { phase: 'reading' as const, paused: false, files: 1, bytes: 2048, compareTotal: 0, compared: 0 };
  assert.equal(progressText(progress), '1 arquivo lido · 2 KiB');
  assert.deepEqual(ranked({ other: 1, videos: 5, audio: 0 }), [['videos', 5], ['other', 1]]);
  const at = (bytes: number) => ({ atUtcMs: 1, bytes, sizes: {} });
  assert.match(growthText([at(1)], String), /próxima análise/);
  assert.equal(growthText([at(1024 ** 3), at(3 * 1024 ** 3)], () => '1º de maio'), 'Cresceu 2 GiB desde 1º de maio.');
});

test('a procura separa por disco o que é seguro do que precisa de conferência', () => {
  const drive = (label: string | null, system: boolean, items: [boolean, number][]) => ({
    id: label ?? 'system', label, system, medium: null, backup: false, space: null,
    result: { atUtcMs: 1, readable: true, files: 1, outside: [], items: items.map(([safe, frees], id) => ({ id, safe, frees }) as SweptItem) },
  }) satisfies Drive;
  const gib = 1024 ** 3;
  const own = drive('C:', true, [[true, gib], [false, 2 * gib], [true, gib]]);
  assert.equal(driveName(own), 'Disco do sistema (C:)');
  assert.equal(driveName({ system: true, label: null }), 'Disco do sistema');
  assert.equal(driveName({ system: false, label: 'D:' }), 'Disco D:');
  assert.equal(leftoversText(leftovers([own])), '2 GiB seguros de apagar · 2 GiB para conferir');
  assert.equal(leftoversText(leftovers([drive('D:', false, [])])), 'Nada para apagar aqui.');
  assert.match(reasonText({ kind: 'temporary', days: 8 }), /sem uso há 8 dias$/);
});
