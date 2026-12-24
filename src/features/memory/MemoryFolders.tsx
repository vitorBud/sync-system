import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { connectApi } from '../connect/api';
import { useConnect } from '../connect/useConnect';
import { memoryApi, memoryErrorMessage } from './api';
import { sharedText, skippedTotal, skipText } from './folderText';
import { indexStates, type Folder, type FolderUse, type IndexAction } from './indexTypes';
import { formatDateTime } from './time';

const consentText: Record<FolderUse, string> = {
  search: 'O SYNC guarda no banco local o nome, a extensão, o tamanho e as datas dos arquivos desta pasta. O conteúdo não é lido.',
  history: 'O SYNC registra no banco local o nome, a localização e o tipo de alteração dos arquivos desta pasta enquanto a Memória estiver ativa.',
};
type Asking = { id: string; what: FolderUse | 'stopSearch' | 'remove' };

/** Quantos computadores recebem cada pasta, pela identificação da autorização de busca. */
function useShares(fingerprints: string, revision: number) {
  const [shares, setShares] = useState<Map<string, number>>();
  useEffect(() => {
    let active = true;
    const keys = fingerprints ? fingerprints.split(',') : [];
    void Promise.all(keys.map(key => connectApi.sharing(key).then(([grant]) => grant))).then(grants => {
      const next = new Map<string, number>();
      for (const grant of grants) {
        if (!grant.categories.includes('files')) continue;
        for (const scope of grant.folders) next.set(scope.id, (next.get(scope.id) ?? 0) + 1);
      }
      if (active) setShares(next);
    }).catch(() => {});
    return () => { active = false; };
  }, [fingerprints, revision]);
  return shares;
}

export function MemoryFolders({ enabled, paused }: { enabled: boolean; paused: boolean }) {
  const { status } = useConnect();
  const [folders, setFolders] = useState<Folder[]>();
  const [revision, setRevision] = useState(0);
  const [adding, setAdding] = useState<{ search: boolean; history: boolean; otherDisk: boolean }>();
  const [asking, setAsking] = useState<Asking>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [feedback, setFeedback] = useState('');
  const shares = useShares((status?.peers ?? []).map(peer => peer.fingerprint).join(','), revision);
  const reading = enabled && !paused && !!folders?.some(folder => folder.search && ['queued', 'running'].includes(folder.search.state));

  useEffect(() => {
    let active = true;
    let sequence = 0;
    let unlisten: (() => void) | undefined;
    async function reload() {
      const request = ++sequence;
      try {
        const result = await memoryApi.folders();
        if (active && request === sequence) setFolders(result);
      } catch (cause) {
        if (active && request === sequence) setError(memoryErrorMessage(cause, 'Não foi possível consultar as pastas autorizadas.'));
      }
    }
    void reload();
    void listen('memory:index-changed', () => void reload()).then(dispose => {
      if (active) unlisten = dispose; else dispose();
    }).catch(() => {});
    const timer = reading ? window.setInterval(() => void reload(), 1250) : undefined;
    return () => { active = false; window.clearInterval(timer); unlisten?.(); };
  }, [reading, revision]);

  async function run(operation: () => Promise<Folder[] | null | void>, done?: string) {
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      const updated = await operation();
      if (updated) setFolders(updated);
      if (updated !== null) {
        setAsking(undefined);
        setAdding(undefined);
        setFeedback(done ?? '');
      }
      setRevision(value => value + 1);
    } catch (cause) {
      setError(memoryErrorMessage(cause, 'Não foi possível alterar esta pasta.'));
    } finally { setBusy(false); }
  }

  const act = (id: string, action: IndexAction) => void run(async () => { await memoryApi.indexAction(id, action); });
  const add = () => {
    if (!adding) return;
    const uses = (['search', 'history'] as const).filter(use => adding[use]);
    void run(() => memoryApi.chooseFolder(uses, adding.otherDisk), 'Pasta autorizada.');
  };

  return <section className="memory-preference-section" aria-labelledby="memory-folders-title">
    <div className="memory-preference-line">
      <div>
        <h3 id="memory-folders-title">Pastas</h3>
        <p>Cada pasta permite só o que você ligar aqui.</p>
      </div>
      {!adding && <button type="button" className="ui-button" disabled={!enabled || busy}
        onClick={() => { setError(''); setFeedback(''); setAdding({ search: false, history: false, otherDisk: false }); }}>Adicionar pasta</button>}
    </div>
    {!enabled && <p role="status">Ative a Memória para autorizar pastas.</p>}
    {adding && <div className="memory-collector-consent glass-surface" role="group" aria-label="Adicionar pasta">
      <p>O que esta pasta vai permitir?</p>
      <label className="check-label"><input type="checkbox" checked={adding.search} disabled={busy}
        onChange={event => setAdding({ ...adding, search: event.target.checked })} /> Buscar arquivos dela no SYNC</label>
      <label className="check-label"><input type="checkbox" checked={adding.history} disabled={busy}
        onChange={event => setAdding({ ...adding, history: event.target.checked })} /> Registrar alterações no histórico</label>
      {adding.search && <p>{consentText.search}</p>}
      {adding.history && <p>{consentText.history}</p>}
      <label className="check-label"><input type="checkbox" checked={adding.otherDisk} disabled={busy}
        onChange={event => setAdding({ ...adding, otherDisk: event.target.checked })} /> A pasta fica em outro disco deste computador</label>
      <p>Compartilhar é outra escolha, feita por computador em Dispositivos.</p>
      <div className="module-tools">
        <button type="button" className="ui-button" disabled={busy} onClick={() => { setError(''); setAdding(undefined); }}>Cancelar</button>
        <button type="button" className="ui-button ui-button-primary" disabled={busy || (!adding.search && !adding.history)} onClick={add}>
          {busy ? 'Aguardando a escolha…' : 'Autorizar e escolher pasta'}</button>
      </div>
    </div>}
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {feedback && <p className="control-feedback" role="status">{feedback}</p>}
    {!folders && !error && <p className="motion-loading" role="status">Consultando pastas…</p>}
    {folders?.length === 0 && !adding && <p>Nenhuma pasta autorizada.</p>}
    {folders?.map(folder => <FolderCard key={folder.path} folder={folder} enabled={enabled} busy={busy}
      computers={shares && folder.search ? shares.get(folder.search.id) ?? 0 : undefined}
      asking={asking?.id === folder.id ? asking.what : undefined}
      ask={what => { setError(''); setFeedback(''); setAsking(what && { id: folder.id, what }); }}
      setUse={(use, on) => void run(() => memoryApi.setFolderUse(folder.id, use, on))}
      remove={() => void run(() => memoryApi.removeFolder(folder.id), 'Pasta removida. Os arquivos e o histórico já registrado ficaram.')}
      act={act} />)}
  </section>;
}

function FolderCard({ folder, enabled, busy, computers, asking, ask, setUse, remove, act }: {
  folder: Folder; enabled: boolean; busy: boolean; computers: number | undefined; asking?: Asking['what'];
  ask: (what?: Asking['what']) => void; setUse: (use: FolderUse, on: boolean) => void; remove: () => void;
  act: (id: string, action: IndexAction) => void;
}) {
  const { search } = folder;
  const left = skippedTotal(folder);
  const working = search?.state === 'queued' || search?.state === 'running';
  const stopped = search?.state === 'paused' || search?.state === 'cancelled';
  const uses: { use: FolderUse; title: string; on: boolean; detail: string }[] = [
    { use: 'search', title: 'Busca neste computador', on: !!search, detail: !search ? 'Desligada.' : [
      indexStates[search.state], search.state === 'running' ? `${search.scanned} lidos` : `${search.scanned} arquivos`,
      search.updatedAtUtcMs !== null && `atualizada em ${formatDateTime(search.updatedAtUtcMs)}`].filter(Boolean).join(' · ') },
    { use: 'history', title: folder.downloads ? 'Histórico de downloads' : 'Histórico', on: folder.history,
      detail: !folder.history ? 'Desligado.' : folder.downloads ? 'Registra os downloads concluídos.' : 'Registra as alterações dos arquivos.' },
  ];
  return <article className="memory-collector memory-folder">
    <p className="memory-folder-path"><strong>{maskedText(folder.label)}</strong>
      <SensitiveValue kind="path" label="Caminho da pasta" value={folder.path} />
      {folder.otherDisk && <small>Outro disco</small>}</p>
    {folder.problem && <p className="control-feedback" role="status">{memoryErrorMessage(folder.problem, 'Esta pasta não pode ser lida agora.')}</p>}
    {uses.map(({ use, title, on, detail }) => <div className="memory-folder-use" key={use}>
      <div><strong>{title}</strong><p>{detail}</p></div>
      <button type="button" className="switch" role="switch" aria-checked={on} aria-label={title}
        disabled={busy || (!on && !enabled)}
        onClick={() => !on ? ask(use) : use === 'search' ? ask('stopSearch') : setUse(use, false)}><span /></button>
    </div>)}
    <div className="memory-folder-use"><div><strong>Compartilhamento</strong><p>{sharedText(folder, computers)}</p></div></div>
    {asking && <div className="memory-collector-consent glass-surface" role="group" aria-label="Confirmar a mudança nesta pasta">
      <p>{asking === 'stopSearch' ? `Os dados desta pasta saem da busca${computers ? ' e deixam de ser compartilhados' : ''}. Os arquivos ficam. Se ligar de novo, escolha outra vez com quem compartilhar.`
        : asking === 'remove' ? 'O SYNC deixa de acompanhar esta pasta e apaga os dados dela da busca e do compartilhamento. Os arquivos e o histórico já registrado ficam.'
          : consentText[asking]}</p>
      <div className="module-tools">
        <button type="button" className="ui-button" disabled={busy} onClick={() => ask()}>Cancelar</button>
        <button type="button" disabled={busy}
          className={asking === 'remove' || asking === 'stopSearch' ? 'ui-button ui-button-danger' : 'ui-button ui-button-primary'}
          onClick={() => asking === 'remove' ? remove() : asking === 'stopSearch' ? setUse('search', false) : setUse(asking, true)}>
          {asking === 'remove' ? 'Remover pasta' : asking === 'stopSearch' ? 'Desligar busca' : 'Permitir'}</button>
      </div>
    </div>}
    {folder.skipped.length > 0 && <details>
      <summary className="module-summary">{left > 0 ? `${left} ${left === 1 ? 'item ficou' : 'itens ficaram'} fora da busca` : 'A busca não cobre tudo'}</summary>
      {folder.skipped.map(item => <div className="memory-folder-skipped" key={item.reason}>
        <p>{skipText(item.reason, item.total)}</p>
        {item.examples.length > 0 && item.reason !== 'limit' && <ul>
          {item.examples.map(example => <li key={example}><SensitiveValue kind="path" label="Pasta fora da busca" value={example} /></li>)}
          {item.total > item.examples.length && <li>e mais {item.total - item.examples.length}</li>}
        </ul>}
      </div>)}
    </details>}
    <div className="module-tools">
      {search && <button type="button" className="ui-button" disabled={busy || !enabled} onClick={() => act(search.id, working ? 'pause' : 'refresh')}>
        {working ? 'Pausar leitura' : stopped ? 'Retomar leitura' : 'Atualizar busca'}</button>}
      <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => ask('remove')}>Remover</button>
    </div>
  </article>;
}
