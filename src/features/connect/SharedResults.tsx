import { useEffect, useState } from 'react';
import { formatDateTime } from '../memory/time';
import { connectApi, connectError, peerLabels, shareLabels, type ShareCategory, type SharedHit, type SharedPage } from './api';
import { useConnect } from './useConnect';

export function SharedResults({ term = '', fingerprint = null, category = null, compact = false }: {
  term?: string; fingerprint?: string | null; category?: ShareCategory | null; compact?: boolean;
}) {
  const { status } = useConnect();
  const revision = status?.sharedRevision;
  const [page, setPage] = useState<SharedPage>();
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState('');
  useEffect(() => {
    let active = true;
    setPage(undefined);
    setError('');
    void connectApi.search({ term, fingerprint, category, offset }).then(result => {
      if (active) setPage(result);
    }).catch(cause => { if (active) setError(connectError(cause)); });
    return () => { active = false; };
  }, [term, fingerprint, category, offset, revision]);
  if (!fingerprint && (!page?.hits.length && !error && offset === 0)) return null;
  return <section className="memory-results" aria-label="Memória compartilhada">
    {!compact && <h3>Memória compartilhada</h3>}
    {error && <p role="alert">{error}</p>}
    {fingerprint && !error && !page && <p role="status" className="motion-loading">Consultando as cópias locais…</p>}
    {page?.hits.length === 0 && fingerprint && <p>Nenhum registro compartilhado para esta consulta.</p>}
    <ul className="memory-record-list">
      {page?.hits.map(hit => {
        const device = status?.peers.find(peer => peer.fingerprint === hit.fingerprint);
        const online = device?.state === 'online';
        return <li key={hit.fingerprint + ':' + hit.item.category + ':' + hit.item.id}>
          <details className="memory-context glass-surface">
            <summary>
              <strong>{hit.item.title}</strong>
              <span>{shareLabels[hit.item.category]} · {hit.name}</span>
              <span>{device ? peerLabels[device.state] : 'Origem indisponível'}{!online && ' · Última cópia conhecida'}</span>
            </summary>
            <div className="memory-context-body">
              {hit.item.detail && <p>{hit.item.detail}</p>}
              <p>Observado {formatDateTime(hit.item.observedAtUtcMs)} · Sincronizado {formatDateTime(hit.syncedAtUtcMs)}</p>
              {hit.item.category === 'files' && (online ? <RequestFile hit={hit} /> : <p>Conecte o dispositivo de origem para solicitar o arquivo.</p>)}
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
        setResult(queued ? `Solicitação enviada a ${hit.name}. Confira o aceite em Dispositivos.`
          : 'O arquivo ou o compartilhamento pode ter mudado, ou já existe uma solicitação pendente.');
      } catch (error) { setResult(connectError(error)); }
      finally { setBusy(false); }
    }}>Solicitar arquivo</button>
    {result && <p role="status">{result}</p>}
  </>;
}
