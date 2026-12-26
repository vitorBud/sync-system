import { useCallback, useEffect, useMemo, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { pairedNames } from '../../core/connectivity';
import { onBackendChange } from '../../platform/changes';
import { useConnect } from '../connect/useConnect';
import { useRemoteComputers } from '../controls/useRemoteComputers';
import { formatDateTime } from '../memory/time';
import { storageApi, storageError, type Report, type StoragePeer } from './api';
import { Categories, Disks, GroupTotals } from './StorageTotals';

function state(peer: StoragePeer) {
  if (peer.supported === false) return 'Precisa de uma versão mais nova do SYNC';
  return peer.responding ? 'Responde agora' : 'Sem comunicação recente';
}

export function StoragePeers({ onOpenDevices }: { onOpenDevices: () => void }) {
  const [peers, setPeers] = useState<StoragePeer[]>();
  const [reports, setReports] = useState<Record<string, Report | null>>({});
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const { status } = useConnect();
  const { remote } = useRemoteComputers();
  const names = useMemo(() => pairedNames(remote?.settings.computers ?? [], status?.peers ?? []), [remote, status]);
  const load = useCallback(() => { void storageApi.peers().then(setPeers).catch(cause => setError(storageError(cause))); }, []);
  useEffect(() => { load(); return onBackendChange(['connect:changed'], load); }, [load]);

  async function perform(key: string, work: () => Promise<void>) {
    setBusy(key);
    setError('');
    try { await work(); } catch (cause) { setError(storageError(cause)); } finally { setBusy(''); }
  }

  return <section className="module-panel glass-surface" aria-labelledby="storage-peers-title">
    <h2 id="storage-peers-title">Seus outros computadores</h2>
    <p>Só totais: discos, tipos de arquivo e grupos, sem nenhum nome. A limpeza é sempre feita no próprio computador.</p>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {peers && !peers.length && <div className="module-empty"><p>Nenhum computador pareado.</p>
      <button type="button" className="ui-button" onClick={onOpenDevices}><Icon name="devices" />Abrir Dispositivos</button></div>}
    <ul className="storage-peers">
      {peers?.map((peer, index) => {
        const name = names.get(peer.fingerprint) ?? 'Dispositivo pareado';
        // A chave do outro computador não vai para o documento.
        const id = `storage-peer-${index}`;
        const report = reports[peer.fingerprint];
        return <li key={peer.fingerprint}>
          <div className="setting-row">
            <div><strong>{name}</strong><small>{state(peer)}</small></div>
            <button type="button" className="ui-button" disabled={!!busy || !peer.responding || peer.supported === false} aria-label={`Ver os totais de ${name}`}
              onClick={() => void perform(peer.fingerprint, async () => {
                const next = await storageApi.ofPeer(peer.fingerprint);
                setReports(current => ({ ...current, [peer.fingerprint]: next }));
              })}><Icon name="eye" />{busy === peer.fingerprint ? 'Consultando…' : 'Ver totais'}</button>
          </div>
          <div className="setting-row">
            <div><span id={id}>Pode ver os totais deste computador</span></div>
            <button type="button" className="switch" role="switch" aria-checked={peer.allowed} aria-labelledby={id} aria-description={name} disabled={!!busy}
              onClick={() => void perform(id, async () => { await storageApi.allow(peer.fingerprint, !peer.allowed); load(); })}><span /></button>
          </div>
          {report === null && <p className="control-feedback" role="status">{name} não permite ver os totais. Abra Armazenamento lá e ligue a permissão para este computador.</p>}
          {report && <div className="storage-report" role="status">
            <Disks disks={report.disks} />
            {report.analyzedAtUtcMs === null ? <p>Ainda não houve análise nesse computador.</p> : <>
              <p>Análise de {formatDateTime(report.analyzedAtUtcMs)}.</p>
              <GroupTotals tallies={report.groups} /><Categories sizes={report.sizes} /></>}
          </div>}
        </li>;
      })}
    </ul>
  </section>;
}
