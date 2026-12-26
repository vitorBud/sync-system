import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { storageApi, storageError, type Entry, type Preview, type Verdict } from './api';
import { cleanedText, itemsText, nearest, reasonText, refusedText } from './text';

/** Itens por confirmação, o mesmo limite do backend. */
const MOST = 500;

/** Escolha, prévia e confirmação. A mesma para a análise das pastas e para a procura nos discos. */
export function useCleaning(onCleaned: () => void) {
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [checking, setChecking] = useState(false);
  const [preview, setPreview] = useState<Preview>();
  const [result, setResult] = useState<Verdict[]>();
  const [error, setError] = useState('');

  function toggle(id: number) {
    setChosen(current => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }
  async function check() {
    setChecking(true);
    setError('');
    setResult(undefined);
    try { setPreview(await storageApi.preview([...chosen])); }
    catch (cause) { setError(storageError(cause)); }
    finally { setChecking(false); }
  }
  function finish(verdicts: Verdict[]) {
    setPreview(undefined);
    setResult(verdicts);
    setChosen(new Set());
    onCleaned();
  }
  return {
    chosen, setChosen, toggle, checking, check, error, setError, result, setResult,
    dialog: preview && <Confirm preview={preview} onClose={() => setPreview(undefined)} onDone={finish} />,
  };
}
export type Cleaning = ReturnType<typeof useCleaning>;

export function CleaningFeedback({ cleaning: { error, result } }: { cleaning: Cleaning }) {
  const summary = result && cleanedText(result);
  return <>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {summary && <div className="storage-result">
      <p className="control-feedback" role={summary.error ? 'alert' : 'status'}>{summary.text}</p>
      <Stayed verdicts={result.filter(item => item.refused)} />
    </div>}
  </>;
}

export function CleaningChoice({ cleaning: { chosen, setChosen, checking, check }, busy, bytes }: { cleaning: Cleaning; busy: boolean; bytes?: number }) {
  if (!chosen.size) return null;
  return <div className="storage-choice" role="status">
    <span>{chosen.size === 1 ? '1 item escolhido' : `${chosen.size.toLocaleString('pt-BR')} itens escolhidos`}{!!bytes && ` · ${formatSize(bytes)}`}
      {chosen.size > MOST && <small> São até {MOST} por vez.</small>}</span>
    <div className="device-actions">
      <button type="button" className="ui-button" disabled={checking} onClick={() => setChosen(new Set())}>Limpar escolha</button>
      <button type="button" className="ui-button ui-button-primary" disabled={busy || checking || chosen.size > MOST} onClick={() => void check()}>
        <Icon name="eye" />{checking ? 'Conferindo…' : 'Ver prévia'}</button>
    </div>
  </div>;
}

export function CleaningItem({ item, cleaning: { chosen, checking, toggle, setError }, busy }: { item: Entry; cleaning: Cleaning; busy: boolean }) {
  return <li>
    {item.cleanable && <input type="checkbox" checked={chosen.has(item.id)} disabled={busy || checking}
      aria-label={`Escolher ${item.name}`} aria-describedby={`storage-item-${item.id}`} onChange={() => toggle(item.id)} />}
    <div>
      <strong><PrivateText value={item.name} /></strong>
      <p id={`storage-item-${item.id}`}>{item.reasons.map(reasonText).join('. ')}.</p>
      <small>Em <PrivateText value={nearest(item)} /> · Mudou em {formatDateTime(item.modifiedAtUtcMs)}</small>
      <small className="storage-place">Caminho <SensitiveValue kind="path" label={`Caminho de ${item.name}`} value={item.place} /></small>
    </div>
    <div className="storage-size"><strong>{formatSize(item.used)}</strong>
      <button type="button" className="ui-button" aria-label={`Mostrar ${item.name} na pasta`}
        onClick={() => { setError(''); void storageApi.reveal(item.id).catch(cause => setError(storageError(cause))); }}><Icon name="folder" />Mostrar</button></div>
  </li>;
}

function Stayed({ verdicts }: { verdicts: Verdict[] }) {
  if (!verdicts.length) return null;
  return <ul className="storage-refused">
    {verdicts.map(item => <li key={item.id}><strong><PrivateText value={item.name || 'Item fora da lista'} /></strong> <span>{refusedText(item.refused!)}</span></li>)}
  </ul>;
}

function Confirm({ preview, onClose, onDone }: { preview: Preview; onClose: () => void; onDone: (verdicts: Verdict[]) => void }) {
  const [working, setWorking] = useState(false);
  const [error, setError] = useState('');
  const { items, refused, frees, token } = preview;
  return <Dialog className="storage-dialog" busy={working} onCancel={onClose}
    title={items.length ? `Mandar ${itemsText(items.length)} para a Lixeira?` : 'Nenhum item pode ir agora'}>
    {close => <>
      {items.length > 0 && <>
        <p>Nada é apagado de vez. {frees ? `O espaço, até ${formatSize(frees)}, só volta quando você esvaziar a Lixeira.` : 'O espaço só volta quando você esvaziar a Lixeira.'} Cada item é conferido de novo antes de sair.</p>
        <ul className="storage-preview">
          {items.map(item => <li key={item.id}><div><strong><PrivateText value={item.name} /></strong>
            <small>{item.folder ? 'Pasta inteira, em ' : 'Em '}<PrivateText value={nearest(item)} />{item.reasons.some(reason => reason.kind === 'synced') && ' · Some também dos outros aparelhos dessa nuvem'}</small></div>
            <span>{formatSize(item.used)}</span></li>)}
        </ul>
      </>}
      {refused.length > 0 && <><h3>{items.length ? 'Ficam onde estão' : 'Por quê'}</h3><Stayed verdicts={refused} /></>}
      {error && <p className="control-feedback" role="alert">{error}</p>}
      {working && <p className="motion-loading" role="status">Conferindo e movendo…</p>}
      <div className="sync-dialog-actions">
        {working ? <button type="button" className="ui-button" onClick={() => void storageApi.cancel()}>Parar</button>
          : <DialogDismiss className="ui-button">{items.length ? 'Cancelar' : 'Fechar'}</DialogDismiss>}
        {token && <button type="button" className="ui-button ui-button-danger" disabled={working || !!error} onClick={async () => {
          setWorking(true);
          try { const verdicts = await storageApi.clean(token); close(() => onDone(verdicts)); }
          catch (cause) { setError(storageError(cause)); setWorking(false); }
        }}>Mandar para a Lixeira</button>}
      </div>
    </>}
  </Dialog>;
}
