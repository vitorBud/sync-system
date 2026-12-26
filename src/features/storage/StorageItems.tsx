import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { PAGE, storageApi, storageError, type Entry, type Group, type Preview, type Tallies, type Verdict } from './api';
import { cleanedText, groups, itemsText, nearest, reasonText, refusedText } from './text';

export function StorageItems({ tallies, revision, busy, onCleaned }: { tallies: Tallies; revision: string; busy: boolean; onCleaned: () => void }) {
  const [group, setGroup] = useState<Group>('candidate');
  const [items, setItems] = useState<Entry[]>();
  const [more, setMore] = useState(false);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [checking, setChecking] = useState(false);
  const [preview, setPreview] = useState<Preview>();
  const [result, setResult] = useState<Verdict[]>();
  const [error, setError] = useState('');
  const latest = useRef(0);
  const about = groups.find(item => item.id === group)!;

  const load = useCallback(async (offset: number) => {
    const id = ++latest.current;
    try {
      const page = await storageApi.items(group, offset);
      if (id !== latest.current) return;
      setItems(current => offset ? [...current ?? [], ...page.filter(item => !current?.some(old => old.id === item.id))] : page);
      setMore(page.length === PAGE);
    } catch (cause) { if (id === latest.current) setError(storageError(cause)); }
  }, [group]);
  useEffect(() => {
    setItems(undefined);
    void load(0);
    return () => { latest.current++; };
  }, [load, revision]);
  // Uma análise nova ou uma pasta retirada troca a lista inteira.
  useEffect(() => { setChosen(new Set()); setResult(undefined); }, [revision]);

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

  const summary = result && cleanedText(result);
  return <section className="module-panel glass-surface" aria-labelledby="storage-items-title">
    <h2 id="storage-items-title">O que ocupa mais espaço</h2>
    <div className="segmented-control storage-tabs" data-group={group} role="group" aria-label="Grupo de itens">
      {groups.map(item => <button key={item.id} type="button" aria-pressed={group === item.id} onClick={() => setGroup(item.id)}>
        {item.name}<small>{tallies[item.id]?.items ?? 0}</small></button>)}
    </div>
    <p>{about.help}{group !== 'keep' && !!tallies[group]?.frees && ` Até ${formatSize(tallies[group].frees)} podem ser liberados.`}</p>
    {error && <p className="control-feedback" role="alert">{error}</p>}
    {summary && <div className="storage-result">
      <p className="control-feedback" role={summary.error ? 'alert' : 'status'}>{summary.text}</p>
      <Stayed verdicts={result.filter(item => item.refused)} />
    </div>}
    {!items ? !error && <p className="module-note motion-loading" role="status">Abrindo a lista…</p>
      : !items.length ? <p className="module-note">{about.empty}</p>
      : <ul className="storage-items">
        {items.map(item => <li key={item.id}>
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
        </li>)}
      </ul>}
    {more && <button type="button" className="ui-button" onClick={() => void load(items?.length ?? 0)}>Mostrar mais</button>}
    {chosen.size > 0 && <div className="storage-choice" role="status">
      <span>{chosen.size === 1 ? '1 item escolhido' : `${chosen.size.toLocaleString('pt-BR')} itens escolhidos`}</span>
      <div className="device-actions">
        <button type="button" className="ui-button" disabled={checking} onClick={() => setChosen(new Set())}>Limpar escolha</button>
        <button type="button" className="ui-button ui-button-primary" disabled={busy || checking} onClick={() => void check()}>
          <Icon name="eye" />{checking ? 'Conferindo…' : 'Ver prévia'}</button>
      </div>
    </div>}
    {preview && <Confirm preview={preview} onClose={() => setPreview(undefined)} onDone={verdicts => {
      setPreview(undefined);
      setResult(verdicts);
      setChosen(new Set());
      void load(0);
      onCleaned();
    }} />}
  </section>;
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
