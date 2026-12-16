import { useEffect, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { listen } from '@tauri-apps/api/event';
import { memoryApi, memoryErrorMessage } from './api';
import type { IndexAction, IndexKind, IndexSource } from './indexTypes';
import { formatDateTime } from './time';

const sources: { kind: IndexKind; title: string; detail: string }[] = [
  { kind: 'files', title: 'Arquivos e documentos', detail: 'Escolha uma pasta como Documentos, Downloads ou um projeto para indexar nomes, extensões, tamanhos e datas.' },
  { kind: 'applications', title: 'Aplicativos instalados', detail: 'Consulta registros de instalação no Windows ou pastas convencionais no Mac. A lista pode ser parcial.' },
  { kind: 'device', title: 'Informações do computador', detail: 'Registra o nome e as informações de sistema e hardware que a plataforma disponibilizar.' },
  { kind: 'games', title: 'Biblioteca de jogos', detail: 'Usa nomes, identificadores e origens já disponíveis na Biblioteca do SYNC.' },
];
const states: Record<IndexSource['state'], string> = {
  queued: 'Na fila', running: 'Indexando', ready: 'Disponível', partial: 'Índice parcial',
  paused: 'Pausada', cancelled: 'Indexação cancelada', unavailable: 'Fonte indisponível',
};

export function MemoryIndexSources({ enabled, paused }: { enabled: boolean; paused: boolean }) {
  const [items, setItems] = useState<IndexSource[]>([]);
  const [ready, setReady] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [authorize, setAuthorize] = useState<IndexKind>();
  const [revoking, setRevoking] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const monitoring = !paused && enabled && items.some(item => item.state === 'queued' || item.state === 'running');

  useEffect(() => {
    let active = true;
    let sequence = 0;
    let unlisten: (() => void) | undefined;
    async function reload() {
      const request = ++sequence;
      try {
        const result = await memoryApi.indexSources();
        if (active && request === sequence) { setItems(result); setReady(true); }
      } catch (cause) {
        if (active && request === sequence) setError(memoryErrorMessage(cause, 'Não foi possível consultar as fontes do índice.'));
      }
    }
    void reload();
    void listen('memory:index-changed', () => void reload()).then(dispose => {
      if (active) unlisten = dispose; else dispose();
    }).catch(() => {});
    const timer = monitoring ? window.setInterval(() => void reload(), 1250) : undefined;
    return () => { active = false; window.clearInterval(timer); unlisten?.(); };
  }, [monitoring, attempt]);

  async function run(operation: () => Promise<void>) {
    setError('');
    setBusy(true);
    try {
      await operation();
      setAttempt(value => value + 1);
    } catch (cause) { setError(memoryErrorMessage(cause, 'Não foi possível alterar esta fonte.')); }
    finally { setBusy(false); }
  }

  function act(id: string, action: IndexAction) {
    void run(async () => {
      setItems(await memoryApi.indexAction(id, action));
      setRevoking(undefined);
    });
  }

  return <section className="memory-preference-section">
    <h3>Índice pessoal</h3>
    <p>Descubra informações que já estavam neste computador. Escolha cada fonte antes de indexar.</p>
    {(!enabled || paused) && <p role="status">{enabled ? 'Os trabalhos retomam quando a Memória sair da pausa.' : 'Ative a Memória para autorizar e indexar novas fontes.'}</p>}
    {!ready && !error && <p className="motion-loading" role="status">Consultando fontes…</p>}
    {sources.map(({ kind, title, detail }) => {
      const matching = items.filter(item => item.kind === kind);
      return <div className="memory-collector" key={kind}>
        <div className="memory-preference-line">
          <strong>{title}</strong>
          {(kind === 'files' || matching.length === 0) && <button type="button" className="ui-button"
            disabled={!enabled || busy} onClick={() => setAuthorize(kind)}>
            {kind === 'files' ? 'Autorizar pasta para o índice' : 'Autorizar'}
          </button>}
        </div>
        <p>{detail}</p>
        {authorize === kind && <div className="memory-collector-consent glass-surface">
          <p>Os metadados serão guardados no banco local. Você pode revogar a fonte e apagar seu índice a qualquer momento.</p>
          {kind === 'files' && <p>A indexação consulta somente metadados dos arquivos da pasta escolhida.</p>}
          <div className="module-tools">
            <button type="button" className="ui-button" disabled={busy} onClick={() => setAuthorize(undefined)}>Cancelar</button>
            <button type="button" className="ui-button ui-button-primary" disabled={busy}
              onClick={() => void run(async () => { await memoryApi.authorizeIndex(kind); setAuthorize(undefined); })}>
              {kind === 'files' ? 'Escolher pasta e autorizar' : 'Autorizar e indexar'}
            </button>
          </div>
        </div>}
        {matching.map(item => <div key={item.id} className="memory-index-source">
          <p><strong>{item.root ? <SensitiveValue kind="path" label="Pasta indexada" value={item.root} /> : item.label}</strong></p>
          <p role="status">{states[item.state]}
            {item.state === 'running' && ` · ${item.scanned} processados`}
            {(item.state === 'ready' || item.state === 'partial') && ` · ${item.scanned} encontrados`}
            {item.reconciliationPending && ' · Verificação agendada'}
            {item.updatedAtUtcMs !== null && ` · Atualizado em ${formatDateTime(item.updatedAtUtcMs)}`}</p>
          {revoking === item.id ? <div>
            <p>Revogar apaga as entradas deste índice. Os arquivos originais e o histórico coletado ficam preservados.</p>
            <div className="module-tools">
              <button type="button" className="ui-button" onClick={() => setRevoking(undefined)}>Voltar</button>
              <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => act(item.id, 'revoke')}>
                Revogar e apagar índice
              </button>
            </div>
          </div> : <div className="module-tools">
            {item.state === 'running' || item.state === 'queued'
              ? <button type="button" className="ui-button" disabled={busy} onClick={() => act(item.id, 'cancel')}>Cancelar indexação</button>
              : <button type="button" className="ui-button" disabled={!enabled || busy} onClick={() => act(item.id, 'refresh')}>
                {item.state === 'paused' || item.state === 'cancelled' ? 'Retomar indexação' : 'Atualizar índice'}
              </button>}
            {item.state !== 'paused' && <button type="button" className="ui-button" disabled={busy} onClick={() => act(item.id, 'pause')}>Pausar fonte</button>}
            <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => setRevoking(item.id)}>Revogar</button>
          </div>}
        </div>)}
      </div>;
    })}
    {error && <p className="control-feedback" role="alert">{error}</p>}
  </section>;
}
