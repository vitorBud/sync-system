import { useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { formatSize } from '../connect/transferText';
import { formatDateTime } from '../memory/time';
import { workspaceApi, type Space } from './api';
import { DialogError } from '../../components/feedback';
import { files, haltText, limits } from './text';
import type { Perform } from './Workspace';

export function SpaceHeader({ space, busy, perform, onReopen }: { space: Space; busy: boolean; perform: Perform; onReopen: () => void }) {
  const [editing, setEditing] = useState<'note' | 'settings' | 'link' | 'remove'>();
  const close = () => setEditing(undefined);
  const receiving = space.links.some(link => link.sends || link.receives);

  return <section className="module-panel glass-surface" aria-labelledby="workspace-space-title">
    <div className="workspace-title">
      <div><h2 id="workspace-space-title" tabIndex={-1}><PrivateText value={space.name} /></h2>
        <p>{space.readAtUtcMs ? `${files(space.files)} · ${formatSize(space.bytes)} · lida em ${formatDateTime(space.readAtUtcMs)}` : 'Lendo a pasta…'}</p>
        <small className="workspace-path">Pasta <SensitiveValue kind="path" label={`Pasta de ${maskedText(space.name)}`} value={space.path} /></small></div>
      <div className="device-actions">
        <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={onReopen}><Icon name="connect" />Reabrir sessão</button>
        {receiving && !space.paused && <button type="button" className="ui-button" disabled={busy}
          onClick={() => void perform(() => workspaceApi.syncNow(space.id), 'Conferindo agora. O resultado aparece em cada computador.')}><Icon name="sync" />Sincronizar agora</button>}
        <button type="button" className="ui-button" disabled={busy} aria-pressed={space.paused}
          onClick={() => void perform(() => workspaceApi.pause(space.id, !space.paused), space.paused ? 'Sincronização retomada.' : 'Em pausa. Nada entra nem sai deste projeto.')}>
          {space.paused ? 'Retomar' : 'Pausar'}</button>
        <button type="button" className="ui-button" disabled={busy} onClick={() => setEditing('settings')}><Icon name="settings" />Ajustes</button>
      </div>
    </div>
    {space.halt && space.halt !== 'decision' && <p className="workspace-stale" role="status">{haltText(space.halt)}</p>}

    <div className="setting-row">
      <div><strong>O que falta</strong><p className="workspace-note">{space.note ? <PrivateText value={space.note} />
        : 'Escreva onde parou. A anotação aparece nos computadores com que você divide este projeto.'}</p></div>
      <button type="button" className="ui-button" disabled={busy} onClick={() => setEditing('note')}><Icon name="edit" />{space.note ? 'Editar' : 'Anotar'}</button>
    </div>
    <div className="setting-row">
      <div><strong>Abre com a sessão</strong>
        <ul className="workspace-shelf">
          <li><Icon name={space.editor ? 'code' : 'folder'} />{space.editor ? 'A pasta no VS Code' : 'A pasta'}</li>
          {space.shelf.map(item => <li key={item.id}><Icon name={item.kind === 'link' ? 'connect' : 'automations'} /><PrivateText value={item.label} />
            {item.url && <SensitiveValue kind="endpoint" label={`Endereço de ${maskedText(item.label)}`} value={item.url} />}
            <button type="button" className="icon-button" disabled={busy} aria-label={`Tirar ${maskedText(item.label)}`} title="Tirar"
              onClick={() => void perform(() => workspaceApi.unshelve(space.id, item.id))}><Icon name="close" /></button></li>)}
        </ul></div>
      <div className="workspace-row-actions">
        <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(() => workspaceApi.addApplication(space.id), 'Aplicativo incluído. Ele fica só neste computador.')}><Icon name="add" />Aplicativo</button>
        <button type="button" className="ui-button" disabled={busy} onClick={() => setEditing('link')}><Icon name="add" />Página</button>
      </div>
    </div>

    {editing === 'note' && <NoteDialog space={space} busy={busy} perform={perform} onClose={close} />}
    {editing === 'settings' && <SettingsDialog space={space} busy={busy} perform={perform} onClose={close} onRemove={() => setEditing('remove')} />}
    {editing === 'link' && <LinkDialog space={space} busy={busy} perform={perform} onClose={close} />}
    {editing === 'remove' && <Dialog title={`Tirar ${maskedText(space.name)} do Workspace?`} busy={busy} onCancel={close}
      description="O SYNC para de dividir e esquece o histórico. Os arquivos continuam na pasta, inclusive as versões guardadas em .sync-system.">
      {dismiss => <><DialogError /><div className="sync-dialog-actions">
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={async () => {
          if (await perform(() => workspaceApi.remove(space.id), 'Projeto retirado. Seus arquivos não foram tocados.')) dismiss(close);
        }}>Tirar</button>
      </div></>}
    </Dialog>}
  </section>;
}

type Editing = { space: Space; busy: boolean; perform: Perform; onClose: () => void };

function NoteDialog({ space, busy, perform, onClose }: Editing) {
  const [note, setNote] = useState(space.note ?? '');
  return <Dialog title="O que falta" busy={busy} onCancel={onClose} className="workspace-dialog"
    description="Os computadores com que você divide este projeto veem este texto. Não escreva senhas aqui.">
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      if (await perform(() => workspaceApi.save({ ...space, note: note.trim() || null }), 'Anotação guardada.')) close(onClose);
    }}>
      <label>Anotação<textarea rows={4} maxLength={500} value={note} disabled={busy} onChange={event => setNote(event.target.value)} /></label>
      <DialogError />
      <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy}>Guardar</button></div>
    </form>}
  </Dialog>;
}

function SettingsDialog({ space, busy, perform, onClose, onRemove }: Editing & { onRemove: () => void }) {
  const [name, setName] = useState(space.name);
  const [editor, setEditor] = useState(space.editor);
  const [largest, setLargest] = useState(space.largest);
  const known = limits.some(item => item.bytes === space.largest);
  return <Dialog title="Ajustes do projeto" busy={busy} onCancel={onClose} className="workspace-dialog">
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      if (await perform(() => workspaceApi.save({ ...space, name: name.trim(), editor, largest }), 'Ajustes guardados.')) close(onClose);
    }}>
      <label>Nome<input value={name} maxLength={80} required disabled={busy} onChange={event => setName(event.target.value)} /></label>
      <label>Maior arquivo que sincroniza<select value={largest} disabled={busy} onChange={event => setLargest(Number(event.target.value))}>
        {!known && <option value={space.largest}>{formatSize(space.largest)}</option>}
        {limits.map(item => <option key={item.bytes} value={item.bytes}>{item.name}</option>)}
      </select></label>
      <label className="check-label"><input type="checkbox" checked={editor} disabled={busy} onChange={event => setEditor(event.target.checked)} />
        Reabrir a pasta no VS Code</label>
      <DialogError />
      <div className="sync-dialog-actions">
        <button type="button" className="ui-button ui-button-danger workspace-remove" disabled={busy} onClick={() => close(onRemove)}>Tirar do Workspace</button>
        <DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy || !name.trim()}>Guardar</button></div>
    </form>}
  </Dialog>;
}

function LinkDialog({ space, busy, perform, onClose }: Editing) {
  const [label, setLabel] = useState('');
  const [url, setUrl] = useState('');
  return <Dialog title="Página do projeto" busy={busy} onCancel={onClose} className="workspace-dialog"
    description="Abre no navegador com a sessão. Os computadores com que você divide este projeto veem o nome e o endereço, e escolhem se querem usar.">
    {close => <form className="device-settings" onSubmit={async event => {
      event.preventDefault();
      if (await perform(() => workspaceApi.addLink(space.id, label.trim(), url.trim()), 'Página incluída.')) close(onClose);
    }}>
      <label>Nome<input value={label} maxLength={80} required disabled={busy} onChange={event => setLabel(event.target.value)} /></label>
      <label>Endereço<input type="url" value={url} maxLength={300} required placeholder="https://" autoComplete="off" spellCheck={false} disabled={busy} onChange={event => setUrl(event.target.value)} /></label>
      <DialogError />
      <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy}>Cancelar</DialogDismiss>
        <button type="submit" className="ui-button ui-button-primary" disabled={busy}>Incluir</button></div>
    </form>}
  </Dialog>;
}
