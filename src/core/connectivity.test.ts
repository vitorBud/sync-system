import assert from 'node:assert/strict';
import test from 'node:test';
import { availability, deviceAvailability, deviceLabel, projectDevices, relinkCandidates, rustdeskConfigured, rustdeskStatus } from './connectivity.ts';
import type { RemoteComputer } from '../features/controls/api.ts';
import type { Peer } from '../features/connect/api.ts';

const pc: RemoteComputer = {
  deviceId: '483ec96e-7540-4ee9-8a44-20dca3be357e', name: 'PC Gamer',
  rustdeskId: '683294615', kind: 'windows-desktop', systemName: 'host-lab', connectFingerprint: 'a'.repeat(64),
};
const avell: RemoteComputer = {
  ...pc, deviceId: '9b1a662a-ae0f-4ac3-974a-051d4539b9d8', name: 'Notebook Gamer Avell',
  rustdeskId: '719823456', kind: 'windows-notebook', connectFingerprint: null,
};
const fixture: Peer = {
  deviceId: '1b6c5767-8322-4abf-81b5-f4ff1963384a', fingerprint: pc.connectFingerprint!,
  name: 'nome anunciado', lastSeenAtUtcMs: 1230, state: 'online', syncing: false,
  sync: { state: 'synced', lastSuccessAtUtcMs: 1230, sentRecords: 0, receivedRecords: 0, receivedFiles: 0,
    sharedFiles: 0, fileLimit: 1000, receiveError: null, exportError: null, shareGap: null },
};

test('a Home conserva identidade, rótulo e posição quando a presença desaparece ou muda', () => {
  const load = () => JSON.parse(JSON.stringify([pc, avell])) as RemoteComputer[];
  const baseline = projectDevices(load(), [fixture]).map(({ id, label }) => [id, label]);
  for (const observations of [[], [{ ...fixture, name: '192.0.2.13', state: 'offline' } as const],
    [{ ...fixture, name: '683294615', state: 'reconnecting' } as const], [fixture]]) {
    assert.deepEqual(projectDevices(load(), observations).map(({ id, label }) => [id, label]), baseline);
  }
});

test('uma tentativa RustDesk cabe mesmo sem Connect; abrir o cliente não confirma a sessão', () => {
  const [device] = projectDevices([pc], []);
  assert.ok(rustdeskConfigured(device.computer));
  assert.equal(availability(device.peer, { state: 'starting', message: '' }).state, 'trying');
  assert.equal(availability(device.peer, { state: 'handedOff', message: '' }).state, 'unknown');
  assert.equal(availability(device.peer, { state: 'failed', message: '' }).state, 'unknown');
  assert.match(rustdeskStatus(device, { localId: null, clientInstalled: false, settings: { computers: [pc] } }), /Instale/);
  assert.ok(!rustdeskConfigured(pc, pc.rustdeskId));
});

test('a Home mostra apenas o tipo de rota confirmado, sem expor o endpoint', () => {
  const withPrivate: Peer = { ...fixture, route: 'private', privateEndpoint: '100.92.31.9:44763' };
  assert.deepEqual(availability(withPrivate), { state: 'available', label: 'Rede privada' });
  assert.equal(availability({ ...withPrivate, route: 'direct' }).label, 'Direta pela internet');
  assert.equal(availability({ ...withPrivate, route: 'relay' }).label, 'Pelo seu servidor');
  assert.deepEqual(availability({ ...withPrivate, route: 'local' }), { state: 'available', label: 'Conexão local' });
  assert.equal(availability({ ...withPrivate, state: 'offline' }).label, 'Sem comunicação recente');
  assert.equal(projectDevices([pc], [withPrivate])[0].id, pc.deviceId);
});

test('identidades anunciadas não substituem aliases nem herdam vínculos de uma chave revogada', () => {
  const devices = projectDevices([pc], [{ ...fixture, fingerprint: 'b'.repeat(64), name: 'PC Gamer' }]);
  assert.equal(devices.length, 2);
  assert.equal(devices[0].label, 'PC Gamer');
  assert.equal(devices[0].peer, undefined);
  assert.equal(devices[1].label, 'Dispositivo pareado');
});

test('IDs, endereços e rótulos técnicos legados ficam fora dos títulos dos cartões', () => {
  for (const name of ['683294615', '683 294 615', 'RustDesk 1', 'PC 683294615', 'PC 192.0.2.4', 'PC 12:34:56:78:9a:bc', 'PC senha=secreta']) {
    assert.equal(deviceLabel(name), 'Computador cadastrado');
  }
  assert.equal(deviceLabel('MacBook Air M1'), 'MacBook Air M1');
});

test('uma troca de chave conhecida não cria outro cartão nem herda a presença antes da confirmação', () => {
  const renewed: Peer = { ...fixture, fingerprint: 'b'.repeat(64), previousFingerprint: pc.connectFingerprint };
  const [device, ...others] = projectDevices([pc, avell], [renewed]);
  assert.deepEqual(others.map(item => item.id), [avell.deviceId]);
  assert.equal(device.peer, undefined);
  assert.equal(device.successor, renewed);
  assert.equal(deviceAvailability(device).state, 'unavailable');
  const linked = projectDevices([{ ...pc, connectFingerprint: renewed.fingerprint }, avell], [renewed]);
  assert.equal(linked[0].peer, renewed);
  assert.equal(linked[0].successor, undefined);
  assert.equal(linked.length, 2);
});

test('só um cadastro que não está respondendo pode receber outro pareamento', () => {
  const stranger: Peer = { ...fixture, deviceId: '7f0f0d1e-13b4-4b89-9a55-5a7a3a6f1d10', fingerprint: 'c'.repeat(64) };
  const devices = projectDevices([pc, avell], [fixture, stranger]);
  assert.deepEqual(relinkCandidates(devices).map(item => item.id), [avell.deviceId]);
});
