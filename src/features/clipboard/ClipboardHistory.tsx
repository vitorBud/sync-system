import { useCallback, useEffect, useRef, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { onBackendChange } from '../../platform/changes';
import { formatDateTime } from '../memory/time';
import { clipboardApi, clipboardError, type Entry, type Overview } from './api';
import { kindLabels, sizeText } from './text';

const keep = [[1, '1 hora'], [24, '1 dia'], [168, '7 dias']] as const;

async function reveal(id: string) {
  const item = await clipboardApi.reveal(id);
  return item.kind === 'image' ? item.source : item.cut ? item.text + '…' : item.text;
}

export function ClipboardHistory({ overview, busy, nameOf, choose }: {
  overview: Overview; busy: boolean; nameOf: (fingerprint: string) => string; choose: (next: Partial<Overview>, note: string) => void;
}) {
  const { history, keepHours, historyAvailable } = overview;
  const [entries, setEntries] = useState<Entry[]>([]);
  const [search, setSearch] = useState('');
  const [working, setWorking] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [note, setNote] = useState<{ text: string; error?: boolean }>();
  const latest = useRef(0);

  const load = useCallback(() => {
    const id = ++latest.current;
    void clipboardApi.history(search).then(found => { if (id === latest.current) setEntries(found); })
      .catch(cause => { if (id === latest.current) setNote({ text: clipboardError(cause), error: true }); });
  }, [search]);
  useEffect(() => {
    if (!historyAvailable) return;
    const timer = window.setTimeout(load, search ? 180 : 0);
    const stop = onBackendChange(['clipboard:changed'], load);
    return () => { latest.current++; window.clearTimeout(timer); stop(); };
  }, [load, search, historyAvailable]);
  useEffect(() => {
    if (!note || note.error) return;
    const timer = window.setTimeout(() => setNote(undefined), 6_000);
    return () => window.clearTimeout(timer);
  }, [note]);

  async function perform(work: () => Promise<void>, text: string) {
    setWorking(true);
    setNote(undefined);
    try { await work(); setNote({ text }); load(); return true; }
    catch (cause) { setNote({ text: clipboardError(cause), error: true }); return false; }
    finally { setWorking(false); }
  }

  return <section className="module-panel glass-surface" aria-labelledby="clipboard-history-title">
    <div className="setting-row clipboard-first">
      <div><h2 id="clipboard-history-title">Histórico</h2>
        <p>{historyAvailable ? 'Guarda o que você copia e o que chega, só neste computador e sem criptografia própria. Conteúdo oculto e senhas ficam de fora.'
          : 'O histórico não pôde ser aberto. Reabra o SYNC para tentar de novo.'}</p></div>
      <button type="button" className="switch" role="switch" aria-checked={history} aria-labelledby="clipboard-history-title"
        disabled={busy || !historyAvailable}
        onClick={() => choose({ history: !history }, history ? 'Histórico desligado. O que já estava guardado vence no prazo.' : 'Histórico ligado.')}><span /></button>
    </div>
    {(history || entries.length > 0 || search) && <>
      <div className="clipboard-history-tools">
        <label>Buscar no conteúdo
          <input type="search" value={search} maxLength={200} autoComplete="off" spellCheck={false}
            onChange={event => setSearch(event.target.value)} /></label>
        <label>Guardar por
          <select value={keepHours} disabled={busy} onChange={event => choose({ keepHours: Number(event.target.value) }, 'Prazo do histórico salvo.')}>
            {keep.map(([hours, label]) => <option key={hours} value={hours}>{label}</option>)}
          </select></label>
        <button type="button" className="ui-button" disabled={!entries.length || working} onClick={() => setClearing(true)}>Apagar tudo</button>
      </div>
      {note && <p className="control-feedback" role={note.error ? 'alert' : 'status'}>{note.text}</p>}
      {entries.length ? <ul className="clipboard-items">
        {entries.map(entry => {
          const what = `${kindLabels[entry.kind]} de ${formatDateTime(entry.atUtcMs)}`;
          return <li key={entry.id}>
            <div>
              <p><strong>{kindLabels[entry.kind]}</strong> <SensitiveValue kind="secret" className="clipboard-content" label={what}
                load={() => reveal(entry.id)} onReadError={() => setNote({ text: 'Este item não pôde ser aberto. Ele pode ter vencido.', error: true })}
                format={entry.kind === 'image' ? source => <img src={source} alt="Imagem guardada no histórico" /> : undefined} /></p>
              <small>{formatDateTime(entry.atUtcMs)} · {entry.origin ? `De ${nameOf(entry.origin)}` : 'Copiado aqui'} · {sizeText(entry.size)}
                {entry.pinned && ' · Fixado'}</small>
            </div>
            <div className="device-actions">
              <button type="button" className="ui-button" disabled={working} aria-label={`Copiar ${what}`}
                onClick={() => void perform(() => clipboardApi.copy(entry.id), 'Copiado. Já pode colar.')}><Icon name="copy" />Copiar</button>
              <button type="button" className="ui-button" disabled={working} aria-pressed={entry.pinned} aria-label={`Fixar ${what}`}
                onClick={() => void perform(() => clipboardApi.pin(entry.id, !entry.pinned), entry.pinned ? 'Item solto. Ele volta a vencer.' : 'Item fixado. Ele não vence.')}>
                {entry.pinned ? 'Soltar' : 'Fixar'}</button>
              <button type="button" className="ui-button ui-button-danger" disabled={working} aria-label={`Apagar ${what}`}
                onClick={() => void perform(() => clipboardApi.forget(entry.id), 'Item apagado.')}>Apagar</button>
            </div>
          </li>;
        })}
      </ul> : <p className="module-note">{search ? 'Nada no histórico combina com a busca. Imagens não entram na busca.' : 'Nada guardado ainda. Copie algo para começar.'}</p>}
    </>}
    {clearing && <Dialog title="Apagar o histórico" busy={working} onCancel={() => setClearing(false)}>
      {close => <>
        <p>Todos os itens guardados neste computador serão apagados, inclusive os fixados. Isso não pode ser desfeito.</p>
        <div className="sync-dialog-actions">
          <DialogDismiss className="ui-button" disabled={working}>Cancelar</DialogDismiss>
          <button type="button" className="ui-button ui-button-danger" disabled={working}
            onClick={async () => { await perform(clipboardApi.clear, 'Histórico apagado.'); close(() => setClearing(false)); }}>Apagar tudo</button>
        </div>
      </>}
    </Dialog>}
  </section>;
}
