import { useCallback, useEffect, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { onBackendChange } from '../../platform/changes';
import { formatDateTime } from '../memory/time';
import { gamesApi, gamesError, type GamesPeer, type Library } from './api';
import { gamesText } from './text';
import type { Perform } from './Games';

function state(peer: GamesPeer) {
  if (peer.supported === false) return 'Precisa de uma versão mais nova do SYNC para mostrar os jogos';
  return peer.responding ? 'Responde agora' : 'Sem comunicação recente';
}

export function GamePeers({ library, busy, perform, nameOf, onPlayThere, onShow, onOpenDevices }: {
  library: Library; busy: boolean; perform: Perform; nameOf: (fingerprint: string) => string;
  onPlayThere: (fingerprint: string) => void; onShow: (fingerprint: string) => void; onOpenDevices: () => void;
}) {
  const [peers, setPeers] = useState<GamesPeer[]>();
  const [error, setError] = useState('');
  const [refused, setRefused] = useState<readonly string[]>([]);
  const load = useCallback(() => {
    void gamesApi.peers().then(next => { setPeers(next); setError(''); }).catch(cause => setError(gamesError(cause)));
  }, []);
  useEffect(() => { load(); return onBackendChange(['connect:changed'], load); }, [load]);

  return <section className="module-panel glass-surface" aria-labelledby="game-peers-title">
    <h2 id="game-peers-title">Seus outros computadores</h2>
    <p>Cada computador decide quem vê os jogos dele: nome, plataforma e espaço, sem caminhos, horas nem contas. Ver a lista não permite abrir nada: para jogar lá, você usa o acesso remoto.</p>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {peers && !peers.length && <div className="module-empty"><p>Nenhum computador pareado.</p>
      <button type="button" className="ui-button" onClick={onOpenDevices}><Icon name="devices" />Abrir Dispositivos</button></div>}
    <ul className="game-peers">
      {peers?.map((peer, index) => {
        const name = nameOf(peer.fingerprint);
        // A chave do outro computador não vai para o documento.
        const id = `game-peer-${index}`;
        const known = library.computers.find(item => item.fingerprint === peer.fingerprint);
        return <li key={peer.fingerprint}>
          <div className="setting-row">
            <div><strong>{name}</strong><small>{state(peer)}</small>
              {known && <small>{gamesText(known.games)} na lista de {formatDateTime(known.readAtUtcMs)}{known.partial && ', incompleta'}</small>}</div>
            <div className="device-actions">
              {known && known.games > 0 && <button type="button" className="ui-button" aria-label={`Ver só os jogos de ${name}`} onClick={() => onShow(peer.fingerprint)}>Ver jogos</button>}
              <button type="button" className="ui-button" disabled={busy || !peer.responding || peer.supported === false} aria-label={`${known ? 'Atualizar' : 'Pedir'} a lista de ${name}`}
                onClick={() => void perform(async () => {
                  const allowed = await gamesApi.askPeer(peer.fingerprint);
                  setRefused(current => [...current.filter(item => item !== peer.fingerprint), ...(allowed ? [] : [peer.fingerprint])]);
                  return allowed;
                }, `Lista de ${name} atualizada.`)}><Icon name="sync" />{known ? 'Atualizar lista' : 'Pedir a lista'}</button>
              <button type="button" className="ui-button" disabled={busy} aria-label={`Jogar em ${name}`} onClick={() => onPlayThere(peer.fingerprint)}><Icon name="power" />Jogar lá</button>
            </div>
          </div>
          {refused.includes(peer.fingerprint) && <p className="control-feedback" role="status">{name} não permite ver os jogos. Abra Biblioteca, Computadores, lá e ligue a permissão para este computador.</p>}
          <div className="setting-row">
            <div><span id={id}>Pode ver os jogos deste computador</span></div>
            <button type="button" className="switch" role="switch" aria-checked={peer.allowed} aria-labelledby={id} aria-description={name} disabled={busy}
              onClick={() => void perform(async () => { await gamesApi.allow(peer.fingerprint, !peer.allowed); load(); })}><span /></button>
          </div>
        </li>;
      })}
    </ul>
  </section>;
}
