import { useCallback, useEffect, useRef, useState } from 'react';
import { formatSize } from '../connect/transferText';
import { PAGE, storageApi, storageError, type Entry, type Group, type Tallies } from './api';
import { CleaningChoice, CleaningFeedback, CleaningItem, useCleaning } from './StorageCleaning';
import { groups } from './text';

export function StorageItems({ tallies, revision, busy, onCleaned }: { tallies: Tallies; revision: string; busy: boolean; onCleaned: () => void }) {
  const [group, setGroup] = useState<Group>('candidate');
  const [items, setItems] = useState<Entry[]>();
  const [more, setMore] = useState(false);
  const latest = useRef(0);
  const about = groups.find(item => item.id === group)!;

  const cleaning = useCleaning(() => { void load(0); onCleaned(); });
  const { setChosen, setError, setResult } = cleaning;
  const load = useCallback(async (offset: number) => {
    const id = ++latest.current;
    try {
      const page = await storageApi.items(group, offset);
      if (id !== latest.current) return;
      setItems(current => offset ? [...current ?? [], ...page.filter(item => !current?.some(old => old.id === item.id))] : page);
      setMore(page.length === PAGE);
    } catch (cause) { if (id === latest.current) setError(storageError(cause)); }
  }, [group, setError]);
  useEffect(() => {
    setItems(undefined);
    void load(0);
    return () => { latest.current++; };
  }, [load, revision]);
  // Uma análise nova ou uma pasta retirada troca a lista inteira.
  useEffect(() => { setChosen(new Set()); setResult(undefined); }, [revision, setChosen, setResult]);

  return <section className="module-panel glass-surface" aria-labelledby="storage-items-title">
    <h2 id="storage-items-title">O que ocupa mais espaço</h2>
    <div className="segmented-control storage-tabs" data-group={group} role="group" aria-label="Grupo de itens">
      {groups.map(item => <button key={item.id} type="button" aria-pressed={group === item.id} onClick={() => setGroup(item.id)}>
        {item.name}<small>{tallies[item.id]?.items ?? 0}</small></button>)}
    </div>
    <p>{about.help}{group !== 'keep' && !!tallies[group]?.frees && ` Até ${formatSize(tallies[group].frees)} podem ser liberados.`}</p>
    <CleaningFeedback cleaning={cleaning} />
    {!items ? !cleaning.error && <p className="module-note motion-loading" role="status">Abrindo a lista…</p>
      : !items.length ? <p className="module-note">{about.empty}</p>
      : <ul className="storage-items">
        {items.map(item => <CleaningItem key={item.id} item={item} cleaning={cleaning} busy={busy} />)}
      </ul>}
    {more && <button type="button" className="ui-button" onClick={() => void load(items?.length ?? 0)}>Mostrar mais</button>}
    <CleaningChoice cleaning={cleaning} busy={busy} />
    {cleaning.dialog}
  </section>;
}
