import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { onBackendChange } from '../../platform/changes';
import { macTitlebar } from '../../platform/window';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { storageApi, storageError, type Drive, type Remainder, type SweptItem } from './api';
import { CleaningChoice, CleaningFeedback, CleaningItem, useCleaning, type Cleaning } from './StorageCleaning';
import { driveName, itemsText, leftovers, leftoversText } from './text';

const FEW = 6;
const outsideText: Record<Remainder['kind'], { name: string; help: string }> = {
  trash: { name: 'Lixeira', help: 'O espaço só volta quando você a esvazia. O SYNC não faz isso por você.' },
  oldWindows: { name: 'Versão anterior do Windows', help: 'Serve para voltar atrás depois de uma atualização. Só o Windows a remove.' },
  windowsUpdate: { name: 'Downloads do Windows Update', help: 'O Windows baixa de novo quando precisar. Só ele deve apagar.' },
};

export function StorageDrives({ busy, focus, onSweep }: { busy: boolean; focus?: object; onSweep: (drives: string[]) => void }) {
  const [drives, setDrives] = useState<Drive[]>();
  const [problem, setProblem] = useState('');
  const latest = useRef(0);
  const all = useRef<HTMLButtonElement>(null);
  const load = useCallback(async () => {
    const id = ++latest.current;
    try {
      const next = await storageApi.drives();
      if (id === latest.current) { setDrives(next); setProblem(''); }
    } catch (cause) { if (id === latest.current) setProblem(storageError(cause)); }
  }, []);
  const cleaning = useCleaning(() => void load());
  const { chosen, setChosen } = cleaning;
  useEffect(() => {
    void load();
    const stop = onBackendChange(['storage:changed'], () => void load());
    return () => { latest.current++; stop(); };
  }, [load]);
  const items = useMemo(() => new Map(drives?.flatMap(drive => drive.result?.items ?? []).map(item => [item.id, item])), [drives]);
  // Um disco procurado de novo traz itens novos. A escolha antiga dele não vale mais.
  useEffect(() => {
    setChosen(current => [...current].every(id => items.has(id)) ? current : new Set([...current].filter(id => items.has(id))));
  }, [items, setChosen]);
  const ready = !!drives;
  useEffect(() => { if (focus && ready) all.current?.focus(); }, [focus, ready]);

  const open = (work: () => Promise<void>) => { setProblem(''); void work().catch(cause => setProblem(storageError(cause))); };
  const usable = drives?.filter(drive => !drive.backup) ?? [];
  const searched = drives?.filter(drive => drive.result) ?? [];
  const bytes = [...chosen].reduce((sum, id) => sum + (items.get(id)?.frees ?? 0), 0);

  return <section className="module-panel glass-surface" aria-labelledby="storage-drives-title">
    <div className="storage-heading"><h2 id="storage-drives-title">Liberar espaço</h2>
      {usable.length > 0 && <button ref={all} type="button" className={'ui-button' + (searched.length ? '' : ' ui-button-primary')} disabled={busy}
        onClick={() => onSweep(usable.map(drive => drive.id))}><Icon name="search" />{usable.length > 1 ? 'Procurar em todos os discos' : searched.length ? 'Procurar de novo' : 'Procurar o que apagar'}</button>}
    </div>
    <p>O SYNC lê nomes, tamanhos e datas do disco que você escolher e separa o que só ocupa espaço. Nada sai sem a sua confirmação, e o resultado some quando você fecha o SYNC.</p>
    {macTitlebar && !searched.length && <p>O macOS pode perguntar se o SYNC pode abrir Mesa, Documentos e Downloads. Se você recusar, essas pastas ficam de fora.</p>}
    {problem && <p className="control-feedback" role="alert">{problem}</p>}
    {!drives ? !problem && <p className="module-note motion-loading" role="status">Procurando os discos…</p>
      : <ul className="storage-disks">{drives.map(drive => <DriveCard key={drive.id} drive={drive} single={usable.length < 2} busy={busy} onSweep={() => onSweep([drive.id])} />)}</ul>}
    <CleaningFeedback cleaning={cleaning} />
    {searched.map(drive => <Found key={drive.id} drive={drive} cleaning={cleaning} busy={busy} open={open} />)}
    <CleaningChoice cleaning={cleaning} busy={busy} bytes={bytes} />
    {cleaning.dialog}
  </section>;
}

function DriveCard({ drive, single, busy, onSweep }: { drive: Drive; single: boolean; busy: boolean; onSweep: () => void }) {
  const { space, result } = drive;
  const share = space?.total ? (space.total - space.free) / space.total : 0;
  const name = driveName(drive);
  return <li>
    <div><strong><PrivateText value={name} />{drive.medium && <small>{drive.medium === 'ssd' ? 'SSD' : 'HD'}</small>}</strong>
      <span>{space ? `${formatSize(space.free)} livres de ${formatSize(space.total)}` : 'Espaço não informado'}</span></div>
    {space && <><span className="storage-meter" role="img" aria-label={`${Math.round(share * 100)}% ocupado`} data-full={share > .9 || undefined}>
      <i style={{ width: `${share * 100}%` }} /></span>
      <small>{Math.round(share * 100)}% ocupado{share > .9 ? ' · Quase cheio' : ''}</small></>}
    <p>{drive.backup ? 'Guarda cópias de segurança. O SYNC não procura nada aqui.'
      : result ? result.readable ? leftoversText(leftovers([drive])) : 'O sistema não deixou ler este disco.'
      : drive.system ? 'A procura fica na sua pasta pessoal. O resto é do sistema e dos programas.' : 'Ainda não procurado.'}</p>
    {!drive.backup && !single && <button type="button" className="ui-button" disabled={busy} aria-label={`Procurar o que apagar em ${name}`}
      onClick={onSweep}>{result ? 'Procurar de novo' : 'Procurar neste disco'}</button>}
  </li>;
}

function Found({ drive, cleaning, busy, open }: { drive: Drive; cleaning: Cleaning; busy: boolean; open: (work: () => Promise<void>) => void }) {
  const result = drive.result!;
  const name = driveName(drive);
  if (!result.items.length && !result.outside.length) return null;
  return <section className="storage-found" aria-label={`O que foi achado em ${name}`}>
    <h3><PrivateText value={name} /></h3>
    <small>{result.files.toLocaleString('pt-BR')} arquivos lidos em {formatDateTime(result.atUtcMs)}</small>
    <Level safe name="Seguro apagar" help="Os programas criam de novo quando precisarem. Feche o programa antes, para ele não estar usando."
      items={result.items.filter(item => item.safe)} cleaning={cleaning} busy={busy} />
    <Level name="Desnecessário, mas confira" help="Parece sobra, mas só você sabe se ainda precisa."
      items={result.items.filter(item => !item.safe)} cleaning={cleaning} busy={busy} />
    {result.outside.length > 0 && <>
      <h4>Fora do alcance do SYNC</h4>
      <ul className="storage-items">{result.outside.map(({ kind, bytes }) => <li key={kind}>
        <div><strong>{outsideText[kind].name}</strong><p>{outsideText[kind].help}</p></div>
        <div className="storage-size"><strong>{bytes === null ? 'Tamanho não informado' : formatSize(bytes)}</strong>
          <button type="button" className="ui-button" onClick={() => open(kind === 'trash' ? storageApi.openTrash : storageApi.openSystem)}>
            {kind === 'trash' ? 'Abrir a Lixeira' : 'Abrir a limpeza do Windows'}</button></div>
      </li>)}</ul>
    </>}
  </section>;
}

function Level({ safe, name, help, items, cleaning, busy }: { safe?: boolean; name: string; help: string; items: SweptItem[]; cleaning: Cleaning; busy: boolean }) {
  const [shown, setShown] = useState(FEW);
  if (!items.length) return null;
  const { chosen, setChosen, checking } = cleaning;
  const whole = items.every(item => chosen.has(item.id));
  return <>
    <div className="storage-heading"><h4>{safe && <Icon name="shield" />}{name}
      <small>{itemsText(items.length)} · {formatSize(items.reduce((sum, item) => sum + item.frees, 0))}</small></h4>
      {/* Só o que é seguro pode ser escolhido de uma vez. */}
      {safe && <button type="button" className="ui-button" disabled={busy || checking} onClick={() => setChosen(current => {
        const next = new Set(current);
        for (const { id } of items) if (whole) next.delete(id); else next.add(id);
        return next;
      })}>{whole ? 'Desmarcar estes' : 'Escolher todos os seguros'}</button>}</div>
    <p>{help}</p>
    <ul className="storage-items">{items.slice(0, shown).map(item => <CleaningItem key={item.id} item={item} cleaning={cleaning} busy={busy} />)}</ul>
    {items.length > shown && <button type="button" className="ui-button" onClick={() => setShown(shown + 60)}>Mostrar mais {Math.min(60, items.length - shown)}</button>}
  </>;
}
