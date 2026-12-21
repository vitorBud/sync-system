import { useEffect, useState } from 'react';
import { routeLabel } from '../../core/connectivity';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { formatDateTime } from '../memory/time';
import { connectApi, connectError, peerLabels, shareLabels, withoutReceivedFiles, type ShareCategory, type SharedHit, type SharedPage } from './api';
import { useConnect } from './useConnect';
import { BridgeWakeButton } from './BridgeWake';

export function SharedResults({ term = '', fingerprint = null, category = null, compact = false }: {
  term?: string; fingerprint?: string | null; category?: ShareCategory | null; compact?: boolean;
}) {
  const { status } = useConnect();
  const revision = status?.sharedRevision;
  const [result, setResult] = useState<{ query: string; page: SharedPage }>();
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState('');
  const query = JSON.stringify([term, fingerprint, category, offset]);
  const page = result?.query === query ? result.page : undefined;
  useEffect(() => {
    let active = true;
    setError('');
    void connectApi.search({ term, fingerprint, category, offset }).then(result => {
      if (active) setResult({ query, page: result });
    }).catch(cause => { if (active) setError(connectError(cause)); });
    return () => { active = false; };
  }, [term, fingerprint, category, offset, query, revision]);
  if (!fingerprint && !term && (!page?.hits.length && !error && offset === 0)) return null;
  const missing = page?.hits.length === 0 && (category === null || category === 'files')
    ? withoutReceivedFiles(status?.peers ?? [], fingerprint) : [];
  return <section className="memory-results" aria-label="Memória compartilhada">
    {!compact && <h3>Memória compartilhada</h3>}
    {error && <p role="alert">{error}</p>}
    {!error && !page && <p role="status" className="motion-loading">Consultando os registros recebidos…</p>}
    {page?.hits.length === 0 && <p>Nenhum registro recebido corresponde a esta busca.</p>}
    {missing.length > 0 && <p>Nenhum arquivo chegou de {missing.map(slot => `Connect ${slot}`).join(', ')}. No outro computador, escolha as pastas em Permissões de compartilhamento.</p>}
    <ul className="memory-record-list">
      {page?.hits.map(hit => {
        const index = status?.peers.findIndex(peer => peer.fingerprint === hit.fingerprint) ?? -1;
        const device = status?.peers[index];
        const online = device?.state === 'online';
        return <li key={hit.fingerprint + ':' + hit.item.category + ':' + hit.item.id}>
          <details className="memory-context glass-surface">
            <summary>
              <strong>{maskedText(hit.item.title)}</strong>
              <span>{shareLabels[hit.item.category]}{device && ` · Connect ${index + 1}`}</span>
              <span>{device ? routeLabel(device.route) ?? peerLabels[device.state] : 'Origem indisponível'}
                {(!online || device.sync?.state === 'error') && ' · Última cópia conhecida'}</span>
            </summary>
            <div className="memory-context-body">
              <p>Origem <SensitiveValue kind="name" label="Dispositivo de origem" value={hit.name} /></p>
              {maskedText(hit.item.title) !== hit.item.title && <p><PrivateText value={hit.item.title} /></p>}
              {hit.item.detail && <p><PrivateText value={hit.item.detail} /></p>}
              <p>Observado {formatDateTime(hit.item.observedAtUtcMs)} · Sincronizado {formatDateTime(hit.syncedAtUtcMs)}</p>
              {hit.item.category === 'files' && (online && device.operationsReady !== false ? <RequestFile hit={hit} /> : <>
                <p>Conecte a origem para confirmar o arquivo e solicitar o envio.</p>
                {device && <BridgeWakeButton peer={device} />}
              </>)}
            </div>
          </details>
        </li>;
      })}
    </ul>
    {(offset > 0 || page?.nextOffset != null) && <div className="memory-action-row">
      <button className="ui-button" type="button" disabled={offset === 0} onClick={() => setOffset(value => Math.max(0, value - 16))}>Anteriores</button>
      <button className="ui-button" type="button" disabled={page?.nextOffset == null}
        onClick={() => { if (page?.nextOffset != null) setOffset(page.nextOffset); }}>Mais resultados</button>
    </div>}
  </section>;
}

function RequestFile({ hit }: { hit: SharedHit }) {
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState('');
  return <>
    <button type="button" className="ui-button" disabled={busy} onClick={async () => {
      setBusy(true);
      setResult('');
      try {
        const queued = await connectApi.requestFile(hit.fingerprint, hit.item.id, hit.item.revision);
        setResult(queued ? 'Pedido enviado. Autorize no outro computador em até 1 minuto. Quando o arquivo chegar, o SYNC avisa aqui para você escolher a pasta.'
          : 'O arquivo ou o compartilhamento pode ter mudado, ou já existe uma solicitação pendente.');
      } catch (error) { setResult(connectError(error)); }
      finally { setBusy(false); }
    }}>Solicitar arquivo</button>
    {result && <p role="status">{result}</p>}
  </>;
}
