import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { onBackendChange } from '../../platform/changes';
import { native } from '../../platform/window';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { storageApi, storageError, type Folder, type Overview, type Progress } from './api';
import { StorageItems } from './StorageItems';
import { StorageMap } from './StorageMap';
import { StoragePeers } from './StoragePeers';
import { StorageDrives } from './StorageDrives';
import { Categories } from './StorageTotals';
import { folderProblems, progressText, skippedText } from './text';
import './storage.css';

export type StorageEntry = { type: 'analyze' | 'sweep' };

export function Storage({ entry, onOpenDevices }: { entry?: StorageEntry; onOpenDevices: () => void }) {
  const [overview, setOverview] = useState<Overview>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean }>();
  const [removing, setRemoving] = useState<Folder>();
  const latest = useRef(0);
  const consumed = useRef<StorageEntry>(undefined);

  const load = useCallback(async () => {
    const id = ++latest.current;
    try { const next = await storageApi.overview(); if (id === latest.current) setOverview(next); }
    catch (cause) { if (id === latest.current) setFeedback({ text: storageError(cause), error: true }); }
  }, []);
  useEffect(() => {
    void load();
    const stop = onBackendChange(['storage:changed'], () => void load());
    return () => { latest.current++; stop(); };
  }, [load]);
  const running = overview?.running;
  const moving = !!running && !running.progress.paused;
  useEffect(() => {
    if (!moving) return;
    const timer = window.setInterval(() => void load(), 1_000);
    return () => window.clearInterval(timer);
  }, [moving, load]);

  const perform = useCallback(async (work: () => Promise<unknown>, text = '') => {
    setBusy(true);
    setFeedback(undefined);
    try { if (await work() !== false && text) setFeedback({ text }); }
    catch (cause) { setFeedback({ text: storageError(cause), error: true }); }
    finally { setBusy(false); void load(); }
  }, [load]);

  // Pedido vindo da central de comandos. Vale uma vez.
  useEffect(() => {
    if (!entry || !overview || entry === consumed.current) return;
    consumed.current = entry;
    if (entry.type === 'sweep') return;
    if (!overview.folders.length) setFeedback({ text: 'Autorize uma pasta para começar.' });
    else if (!overview.running) void perform(storageApi.start);
  }, [entry, overview, perform]);

  const folders = overview?.folders ?? [];
  const analysis = overview?.analysis;
  const locked = !native || busy || !overview;
  const analyzing = running?.task === 'analysis';
  const sweeping = running?.task === 'sweep';
  const skipped = analysis ? skippedText(analysis.skipped, analysis.cloudFiles) : '';

  return <div className="module storage-view">
    <header className="module-header"><h1>Armazenamento</h1>
      {folders.length > 0 && !analyzing && <button type="button" className="ui-button ui-button-primary" disabled={locked || !!running}
        onClick={() => void perform(storageApi.start)}><Icon name="search" />{analysis ? 'Analisar de novo' : 'Analisar agora'}</button>}
    </header>
    {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
    {!native && <p className="module-note">Abra o aplicativo desktop para analisar o armazenamento.</p>}
    {!overview && !feedback && <p className="module-note motion-loading" role="status">Consultando os discos…</p>}
    {(analyzing || sweeping) && <Running sweep={sweeping} progress={running.progress} busy={busy} perform={perform} />}

    {overview && <>
      {native && <StorageDrives busy={locked || !!running} focus={entry?.type === 'sweep' ? entry : undefined}
        onSweep={drives => void perform(() => storageApi.sweep(drives))} />}
      {analysis && <section className="module-panel glass-surface" aria-labelledby="storage-found-title">
          <h2 id="storage-found-title">O que a análise encontrou</h2>
          <p>{analysis.files.toLocaleString('pt-BR')} arquivos em {formatDateTime(analysis.atUtcMs)}. O resto do disco, com o sistema e os programas, não foi lido.</p>
          <Categories sizes={analysis.sizes} />
          {skipped && <p>{skipped}{analysis.cloudBytes > 0 && ` Os da nuvem têm ${formatSize(analysis.cloudBytes)} e não foram baixados.`}</p>}
      </section>}

      {analysis && <StorageItems tallies={analysis.groups} revision={[analysis.atUtcMs, ...folders.map(folder => folder.id)].join()} busy={locked || !!running} onCleaned={() => void load()} />}
      <StorageMap folders={folders} />

      <section className="module-panel glass-surface" aria-labelledby="storage-folders-title">
        <h2 id="storage-folders-title">Pastas analisadas</h2>
        <p>A análise lê nomes, tamanhos e datas. Para achar cópias, também compara o conteúdo de arquivos do mesmo tamanho, sem guardar nada dele.
          Só começa quando você pede. Outro computador só vê os totais, e só se você permitir. Esta permissão é separada da Memória.</p>
        {folders.length > 0 && <ul className="storage-folders">
          {folders.map(folder => <li key={folder.id}>
            <div><strong>{folder.label}</strong>
              <small>{folder.problem ? folderProblems[folder.problem] : folder.analyzedAtUtcMs ? `Analisada em ${formatDateTime(folder.analyzedAtUtcMs)}` : 'Ainda não analisada'}</small>
              <small className="storage-place">Caminho <SensitiveValue kind="path" label={`Caminho de ${folder.label}`} value={folder.path} /></small></div>
            <button type="button" className="ui-button" disabled={locked} aria-label={`Retirar ${folder.label}`} onClick={() => setRemoving(folder)}>Retirar</button>
          </li>)}
        </ul>}
        <div className="device-actions">
          {!folders.some(folder => folder.whole) && <button type="button" className={'ui-button' + (folders.length ? '' : ' ui-button-primary')} disabled={locked || !!running}
            onClick={() => void perform(() => storageApi.addFolder(true), 'Pasta pessoal autorizada. Comece a análise quando quiser.')}><Icon name="overview" />Autorizar minha pasta pessoal</button>}
          <button type="button" className="ui-button" disabled={locked || !!running}
            onClick={() => void perform(() => storageApi.addFolder(false), 'Pasta autorizada. Comece a análise quando quiser.')}><Icon name="add" />Escolher uma pasta</button>
          {analysis && <button type="button" className="ui-button" disabled={locked || !!running}
            onClick={() => void perform(storageApi.forget, 'Resultados e histórico apagados. Seus arquivos não foram tocados.')}>Apagar resultados</button>}
        </div>
      </section>
      <StoragePeers onOpenDevices={onOpenDevices} />
    </>}

    {removing && <Dialog title={`Retirar ${removing.label}?`} busy={busy} onCancel={() => setRemoving(undefined)}
      description="O SYNC esquece os resultados e o histórico desta pasta. Os arquivos continuam onde estão.">
      {close => <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={async () => {
          await perform(() => storageApi.removeFolder(removing.id), 'Pasta retirada.');
          close(() => setRemoving(undefined));
        }}>Retirar</button>
      </div>}
    </Dialog>}
  </div>;
}

function Running({ sweep, progress, busy, perform }: { sweep: boolean; progress: Progress; busy: boolean; perform: (work: () => Promise<unknown>, text?: string) => Promise<void> }) {
  const comparing = progress.phase === 'comparing' && progress.compareTotal > 0;
  return <section className="module-panel glass-surface storage-running" aria-labelledby="storage-running-title">
    <h2 id="storage-running-title">{sweep ? progress.paused ? 'Procura em pausa' : 'Procurando nos discos' : progress.paused ? 'Análise em pausa' : 'Analisando'}</h2>
    {/* Sem saber quantos arquivos existem, a leitura não promete uma porcentagem. */}
    {comparing && <progress className="transfer-progress" max={progress.compareTotal} value={progress.compared} aria-label="Comparação de arquivos" />}
    <p className={progress.paused ? undefined : 'motion-loading'}>{progressText(progress)}</p>
    <div className="device-actions">
      <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(() => storageApi.pause(!progress.paused))}>{progress.paused ? 'Continuar' : 'Pausar'}</button>
      <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(storageApi.cancel, sweep ? 'Procura cancelada. Os discos já lidos continuam na lista.' : 'Análise cancelada. O resultado anterior continua valendo.')}>Cancelar</button>
    </div>
  </section>;
}
