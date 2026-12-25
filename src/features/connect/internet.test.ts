import assert from 'node:assert/strict';
import test from 'node:test';
import { connectError, peerInternetText, type Internet, type PeerInternet } from './api.ts';

const own: Internet = { enabled: true, server: 'https://casa.example', id: null, state: 'ready' };
const peer: PeerInternet = { allowed: true, state: 'ready', server: 'https://casa.example' };

test('cada etapa que falta para usar a internet diz o próximo passo', () => {
  assert.match(peerInternetText(peer, own), /^Pronta/);
  assert.match(peerInternetText({ ...peer, state: 'waiting', server: null }, own), /permitir no outro/);
  assert.match(peerInternetText({ ...peer, state: 'otherServer' }, own), /mesmo/);
  assert.match(peerInternetText({ ...peer, state: 'off' }, { ...own, enabled: false }), /Falta ligar/);
  assert.match(peerInternetText({ ...peer, state: 'off' }, { ...own, server: null }), /Falta configurar/);
  assert.match(peerInternetText({ ...peer, allowed: false, state: 'waiting' }, own), /^Desligada/);
});

test('um servidor público é recusado com o motivo', () => {
  assert.match(connectError('connectSharedServer'), /público/);
  assert.match(connectError('connectInternetAddress'), /https/);
});
