import { invoke } from '@tauri-apps/api/core';
import { useEffect, useId, useState } from 'react';
import type { FormEvent } from 'react';
import { native } from '../../platform/window';

import { connectRemoteComputer, readRemoteComputers, type RemoteComputer, type RemoteState } from './api';

type Draft = { originalId: string | null; computer: RemoteComputer };

export function RemoteComputers({ onOpenGuide, startAdding = false }: {
  onOpenGuide?: () => void;
  startAdding?: boolean;
}) {
  const heading = useId();
  const [state, setState] = useState<RemoteState | null>(null);
  const [draft, setDraft] = useState<Draft | null>(() =>
    native && startAdding ? { originalId: null, computer: { name: '', id: '' } } : null,
  );
  const [busy, setBusy] = useState<string | null>(native ? 'refresh' : null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);

  useEffect(() => {
    if (!native) return;
    let mounted = true;
    readRemoteComputers()
      .then(value => { if (mounted) setState(value); })
      .catch(error => { if (mounted) setFeedback({ text: String(error), error: true }); })
      .finally(() => { if (mounted) setBusy(null); });
    return () => { mounted = false; };
  }, []);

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
    const settings = { computers };
    await invoke('save_remote_computers', { settings });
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

  return <section className="card remote-computers" aria-labelledby={heading}>
    <div className="device-heading">
      <h2 id={heading}>Acesso remoto</h2>
      <span className="device-badge">RustDesk</span>
    </div>
    {!native && <p>Abra o Sync System para desktop para configurar uma conexão.</p>}
    {state && !state.clientInstalled && <p>Instale o RustDesk neste computador e nos que você quer acessar.</p>}
    {state?.clientInstalled && <div className="remote-local" aria-label="ID deste computador">
      <div>
        <strong>Este computador</strong>
        {state.localId
          ? <p>Seu ID do RustDesk <code>{state.localId}</code></p>
          : <p>Veja seu ID na tela inicial do RustDesk.</p>}
      </div>
      <div className="device-actions">
        {state.localId && <button type="button" disabled={Boolean(busy)}
          onClick={() => void run('copy', async () => {
            if (!state.localId) return;
            await navigator.clipboard.writeText(state.localId);
            setFeedback({ text: 'ID copiado. Cole no Sync do outro computador.' });
          })}>Copiar meu ID</button>}
        <button type="button" disabled={Boolean(busy)}
          onClick={() => void run('open', () => invoke('open_remote_client'))}>Abrir RustDesk</button>
      </div>
    </div>}
    {computers.length > 0 && <ul className="remote-computer-list">
      {computers.map(computer => <li key={computer.id}>
        <div>
          <strong>{computer.name}</strong>
          <small>ID {computer.id}</small>
        </div>
        <div className="device-actions">
          <button
            type="button"
            className="primary-action"
            aria-label={'Conectar a ' + computer.name}
            disabled={Boolean(busy || draft || !state?.clientInstalled || state.localId === computer.id)}
            onClick={() => connect(computer)}
          >{busy === computer.id ? 'Abrindo…' : 'Conectar'}</button>
          <button type="button" aria-label={'Editar ' + computer.name}
            disabled={Boolean(busy || draft)} onClick={() => edit(computer)}>Editar</button>
        </div>
      </li>)}
    </ul>}
    {state?.clientInstalled && computers.length === 0 && !draft && <p>
      Adicione um computador usando o ID que aparece no RustDesk dele.
    </p>}
    {draft && <form className="device-settings remote-computer-settings" onSubmit={save}>
      <div className="remote-computer-inputs">
        <label>Nome do outro computador
          <input type="text" autoComplete="off" required placeholder="Ex.: Meu notebook" maxLength={60}
            disabled={Boolean(busy)} value={draft.computer.name}
            onChange={event => setDraft({ ...draft, computer: { ...draft.computer, name: event.target.value } })} />
        </label>
        <label>ID do RustDesk do outro computador
          <input type="text" inputMode="numeric" autoComplete="off" required
            placeholder="Ex.: 123 456 789" maxLength={24} disabled={Boolean(busy)} value={draft.computer.id}
            onChange={event => setDraft({ ...draft, computer: { ...draft.computer, id: event.target.value } })} />
        </label>
      </div>
      <div className="device-actions">
        <button type="submit" className="primary-action" disabled={Boolean(busy || !state)}>
          {busy === 'save' ? 'Salvando…' : 'Salvar computador'}
        </button>
        <button type="button" disabled={Boolean(busy)} onClick={() => { setDraft(null); setFeedback(null); }}>
          Cancelar
        </button>
        {draft.originalId !== null && <button type="button" className="danger-btn" disabled={Boolean(busy)}
          onClick={() => void run('remove', () => saveComputers(
            computers.filter(computer => computer.id !== draft.originalId), 'Computador removido.',
          ))}>Remover da lista</button>}
      </div>
    </form>}
    {!draft && <div className="device-actions">
      {native && <>
        <button type="button" disabled={Boolean(busy || !state)} onClick={() => edit()}>Adicionar computador</button>
        {!state?.clientInstalled && <button type="button" disabled={Boolean(busy)}
          onClick={() => void run('guide', () => invoke('open_rustdesk_guide'))}>Instalar RustDesk</button>}
        {(!state?.clientInstalled || !state.localId) && <button type="button" disabled={Boolean(busy)}
          onClick={() => void run('refresh', async () => setState(await readRemoteComputers()))}>
          {busy === 'refresh' ? 'Verificando…' : 'Verificar RustDesk'}
        </button>}
      </>}
      {onOpenGuide && <button type="button" className="guide-link-btn" onClick={onOpenGuide}>
        Como conectar computadores
      </button>}
    </div>}
    {feedback && <div className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</div>}
  </section>;
}
