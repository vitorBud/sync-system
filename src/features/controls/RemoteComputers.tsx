import { invoke } from '@tauri-apps/api/core';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { useEffect, useId, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { native } from '../../platform/window';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { computerSetup, readLocalSetup, saveLocalSetup, SetupIcon, SetupPicker } from '../overview/LocalSetup';

import { connectRemoteComputer, readRemoteComputers, removeRemoteComputer, saveRemoteComputers,
  type RemoteComputer, type RemoteState } from './api';
import { RemoveComputerDialog } from './RemoveComputerDialog';

type Draft = { originalId: string | null; computer: RemoteComputer };

export function RemoteComputers({ onOpenGuide, startAdding = false, startEditId, localDetail, localAction }: {
  onOpenGuide?: () => void;
  startAdding?: boolean;
  startEditId?: string;
  localDetail?: string;
  localAction?: ReactNode;
}) {
  const heading = useId();
  const [localSetup, setLocalSetup] = useState(readLocalSetup);
  const [identifying, setIdentifying] = useState(false);
  const [activeId, setActiveId] = useState<string>();
  const [state, setState] = useState<RemoteState | null>(null);
  const [draft, setDraft] = useState<Draft | null>(() =>
    native && startAdding ? { originalId: null, computer: { name: '', id: '' } } : null,
  );
  const [busy, setBusy] = useState<string | null>(native ? 'refresh' : null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);
  const [removing, setRemoving] = useState<RemoteComputer | null>(null);

  useEffect(() => {
    if (!native) return;
    let mounted = true;
    readRemoteComputers()
      .then(value => {
        if (!mounted) return;
        setState(value);
        if (startEditId !== undefined) {
          const computer = value.settings.computers.find(entry => entry.id === startEditId);
          if (computer) setDraft({ originalId: computer.id, computer });
          else setFeedback({ text: 'O computador selecionado não está mais cadastrado.', error: true });
        }
      })
      .catch(error => { if (mounted) setFeedback({ text: String(error), error: true }); })
      .finally(() => { if (mounted) setBusy(null); });
    return () => { mounted = false; };
  }, [startEditId]);

  async function run(action: string, task: () => Promise<void>) {
    setBusy(action);
    setFeedback(null);
    try {
      await task();
    } catch (error) {
      setFeedback({ text: String(error), error: true });
    } finally {
      setBusy(null);
    }
  }

  async function saveComputers(computers: RemoteComputer[], message: string) {
    const settings = await saveRemoteComputers(computers);
    setState(current => current && { ...current, settings });
    setDraft(null);
    setFeedback({ text: message });
  }

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!state || !draft) return;
    const computer = {
      name: draft.computer.name.trim(),
      id: draft.computer.id.replace(/\s/g, '').replace(/^0+/, ''),
    };
    const { computers } = state.settings;
    void run('save', async () => {
      if (computer.id === state.localId) {
        throw new Error('Esse é o ID deste computador. Copie o ID no outro aparelho.');
      }
      const updated = draft.originalId === null
        ? [...computers, computer]
        : computers.map(entry => entry.id === draft.originalId ? computer : entry);
      await saveComputers(updated, 'Computador salvo.');
    });
  }

  function edit(computer?: RemoteComputer) {
    setFeedback(null);
    setDraft({
      originalId: computer?.id ?? null,
      computer: computer ?? { name: '', id: '' },
    });
  }

  function connect(computer: RemoteComputer) {
    void run(computer.id, async () => {
      await connectRemoteComputer(computer.id);
      setFeedback({ text: 'Continue a conexão na janela do RustDesk.' });
    });
  }

  const computers = state?.settings.computers ?? [];
  const editedComputer = computers.find(computer => computer.id === draft?.originalId);

  return <>
    <section className="module-panel glass-surface device-local-panel" aria-label="Este computador">
      <div className="device-local-identity">
        <div className="device-emblem"><SetupIcon setup={localSetup} /></div>
        <div className="device-local-title">
          {localSetup && <span>Este computador</span>}
          <h2>{localSetup?.label ?? 'Este computador'}</h2>
          {native && localDetail && <p>{localDetail}</p>}
          <div className="device-actions">
            <button className="ui-button" type="button" onClick={() => setIdentifying(true)}>
              {localSetup ? 'Alterar identificação' : 'Identificar dispositivo'}
            </button>
            {localAction}
          </div>
        </div>
      </div>
      <div className="device-rustdesk">
        <h2>RustDesk</h2>
        {!native && <p>Abra o Sync System para desktop para configurar uma conexão.</p>}
        {state?.localId && <p>Seu ID <SensitiveValue kind="rustdesk" label="Seu ID RustDesk" value={state.localId} /></p>}
        {state?.clientInstalled && !state.localId && <p>Veja seu ID na tela inicial do RustDesk.</p>}
        {state && !state.clientInstalled && <p>Instale o RustDesk em cada computador que você quer conectar.</p>}
        {busy === 'refresh' && !state && <p role="status">Verificando RustDesk…</p>}
        <div className="device-actions">
          {state?.localId && <button className="ui-button" type="button" disabled={Boolean(busy)}
            onClick={() => void run('copy', async () => {
              if (!state.localId) return;
              await navigator.clipboard.writeText(state.localId);
              setFeedback({ text: 'ID copiado. Cole no Sync do outro computador.' });
            })}>Copiar meu ID</button>}
          {state?.clientInstalled && <button className="ui-button" type="button" disabled={Boolean(busy)}
            onClick={() => void run('open', () => invoke('open_remote_client'))}>Abrir RustDesk</button>}
          {native && !state?.clientInstalled && <button className="ui-button" type="button" disabled={Boolean(busy)}
            onClick={() => void run('guide', () => invoke('open_rustdesk_guide'))}>Instalar RustDesk</button>}
          {native && !state?.localId && <button className="ui-button" type="button" disabled={Boolean(busy)}
            onClick={() => void run('refresh', async () => setState(await readRemoteComputers()))}>
            {busy === 'refresh' ? 'Verificando…' : 'Verificar RustDesk'}
          </button>}
        </div>
      </div>
    </section>
    <section className="remote-computers" aria-labelledby={heading}>
      <header className="device-list-header">
        <h2 id={heading}>Computadores cadastrados</h2>
        <div className="module-tools">
          {onOpenGuide && <button type="button" className="ui-button" onClick={onOpenGuide}>Como conectar</button>}
          {native && <button type="button" className="ui-button ui-button-primary" disabled={Boolean(busy || !state || draft)}
            onClick={() => edit()}>Adicionar computador</button>}
        </div>
      </header>
      {feedback && <p className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
      {draft && state && <form className="module-panel glass-surface device-settings remote-computer-settings" onSubmit={save}>
        <h2>{draft.originalId === null ? 'Novo computador' : 'Editar computador'}</h2>
        <div className="remote-computer-inputs">
          <SensitiveInput kind="name" label="Nome do outro computador" required maxLength={60}
            disabled={Boolean(busy)} value={draft.computer.name}
            onChange={name => setDraft({ ...draft, computer: { ...draft.computer, name } })} />
          <SensitiveInput kind="rustdesk" label="ID RustDesk do outro computador" inputMode="numeric" required
            maxLength={24} disabled={Boolean(busy)} value={draft.computer.id}
            onChange={id => setDraft({ ...draft, computer: { ...draft.computer, id } })} />
        </div>
        <div className="device-actions">
          <button type="submit" className="ui-button ui-button-primary"
            disabled={Boolean(busy) || !draft.computer.name.trim() || !draft.computer.id.trim()}>
            {busy === 'save' ? 'Salvando…' : 'Salvar computador'}
          </button>
          <button className="ui-button" type="button" disabled={Boolean(busy)} onClick={() => { setDraft(null); setFeedback(null); }}>
            Cancelar
          </button>
          {editedComputer && <button type="button" className="ui-button ui-button-danger" disabled={Boolean(busy)}
            onClick={() => { setFeedback(null); setRemoving(editedComputer); }}>Remover da lista</button>}
        </div>
      </form>}
      {computers.length > 0 && <ul className="remote-computer-list">
        {computers.map((computer, index) => {
          const active = activeId === computer.id;
          const alias = `Computador ${index + 1}`;
          return <li key={computer.id} className="remote-device-card glass-surface">
            <button type="button" className="remote-device-toggle" aria-expanded={active}
              onClick={() => setActiveId(active ? undefined : computer.id)}>
              <span className="device-emblem"><SetupIcon setup={computerSetup(computer.name)} /></span>
              <span><strong>{alias}</strong><small>Cadastrado no RustDesk</small></span>
              <Icon name="chevron" />
            </button>
            {active && <div className="device-actions remote-device-actions">
              <p className="sensitive-device-details">
                <SensitiveValue kind="name" label="Nome do computador cadastrado" value={computer.name} />
                <span>ID RustDesk <SensitiveValue kind="rustdesk" label="ID RustDesk cadastrado" value={computer.id} /></span>
              </p>
              <button type="button" className="ui-button ui-button-primary" aria-label={'Conectar a ' + alias}
                disabled={Boolean(busy || draft || !state?.clientInstalled || state.localId === computer.id)}
                onClick={() => connect(computer)}>{busy === computer.id ? 'Abrindo…' : 'Conectar'}</button>
              <button className="ui-button" type="button" aria-label={'Editar ' + alias}
                disabled={Boolean(busy || draft)} onClick={() => edit(computer)}>Editar</button>
            </div>}
          </li>;
        })}
      </ul>}
      {state && computers.length === 0 && !draft && <div className="module-empty">
        <h3>Nenhum computador cadastrado</h3>
        <p>Para adicionar seu outro PC, notebook ou Mac, copie o ID que aparece no RustDesk dele.</p>
      </div>}
    </section>
    {identifying && <Dialog title="Identificar este computador" onCancel={() => setIdentifying(false)}>
      {close => <><SetupPicker current={localSetup} onSelect={setup => {
        saveLocalSetup(setup);
        setLocalSetup(setup);
        close();
      }} />
      <div className="sync-dialog-actions">
        <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
      </div></>}
    </Dialog>}
    {removing && <RemoveComputerDialog computer={removing} busy={busy === 'remove'}
      error={feedback?.error ? feedback.text : undefined} onCancel={() => { setRemoving(null); setFeedback(null); }}
      onConfirm={close => void run('remove', async () => {
        const settings = await removeRemoteComputer(computers, removing.id);
        setState(current => current && { ...current, settings });
        close(() => setRemoving(null));
        setDraft(null);
        setFeedback({ text: 'Computador removido.' });
      })} />}
  </>;
}
