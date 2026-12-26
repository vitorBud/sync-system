import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { RemoteDevice } from '../../core/connectivity.ts';
import { deviceLinks, mapCapacity, placeConstellation } from './constellation.ts';

const sizes = [[640, 330, 0], [700, 400, 0], [860, 560, 208], [1120, 620, 208], [1700, 900, 208]] as const;

test('nada sai do mapa nem se sobrepõe, em todos os tamanhos e quantidades', () => {
  for (const [width, height, inset] of sizes) for (let count = 0; count <= mapCapacity(height); count++) {
    const { core, modules, computers } = placeConstellation({ width, height, inset, modules: 6, links: Array(count).fill(6) });
    const label = `${width}x${height} com ${count}`;
    for (const point of modules) {
      assert.ok(point.x >= inset + 120 && point.x < core.x - core.r - 14, label);
      assert.ok(point.y >= 18 && point.y <= height - 18, label);
    }
    for (const point of computers) {
      assert.ok(point.x > core.x + core.r + 18 && point.x <= width - 150, label);
      assert.ok(point.y >= 24 && point.y <= height - 24, label);
      for (const link of point.links) assert.ok(link.y >= 8 && link.y <= height - 8 && link.x - 11 > core.x + core.r, label);
    }
    for (const list of [modules, computers]) list.slice(1).forEach((point, index) => assert.ok(point.y - list[index].y >= 44, label));
  }
});

test('as ligações mostram só o que está ligado', () => {
  const sync = { sharedFiles: 0, receivedFiles: 0 };
  const device = { id: 'a', label: 'PC', peer: { sync } } as unknown as RemoteDevice;
  const off = { rustdesk: false, wake: false };
  assert.deepEqual(deviceLinks(device, off), []);
  assert.deepEqual(deviceLinks(device, { ...off, clipboard: { send: false, receive: false },
    remote: { permission: { view: false, control: false, audio: false }, unattended: false }, storage: false }), []);
  const links = deviceLinks({ ...device, peer: { sync: { sharedFiles: 40, receivedFiles: 0 } } } as unknown as RemoteDevice, {
    rustdesk: true, wake: true, storage: true, projects: 2, clipboard: { send: false, receive: true },
    remote: { permission: { view: true, control: true, audio: false }, unattended: true },
  });
  assert.deepEqual(links.map(link => link.id), ['files', 'clipboard', 'workspace', 'remote', 'storage', 'rustdesk', 'wake']);
  assert.equal(links[2].text, 'Divide 2 projetos no Workspace');
  // Entrada sem aceite precisa aparecer por extenso.
  assert.equal(links[3].text, 'Pode ver e controlar esta tela, sem ninguém aceitar');
});
