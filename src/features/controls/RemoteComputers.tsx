import { invoke } from '@tauri-apps/api/core';
import { useEffect, useId, useState } from 'react';
import type { FormEvent } from 'react';
import { native } from '../../platform/window';

const computers = [
  { id: 'desktop', name: 'PC gamer' },
  { id: 'notebook', name: 'Notebook gamer' },
  { id: 'macbook', name: 'MacBook M1' },
] as const;

type Computer = typeof computers[number]['id'];
type Settings = {
  localComputer: Computer | null;
  ids: Partial<Record<Computer, string>>;
};
type RemoteState = {
  settings: Settings;
  clientInstalled: boolean;
};

const initialSettings: Settings = { localComputer: null, ids: {} };

export function RemoteComputers() {
  const heading = useId();
  const [state, setState] = useState<RemoteState | null>(null);
  const [draft, setDraft] = useState<Settings | null>(null);
  const [busy, setBusy] = useState<string | null>(native ? 'refresh' : null);
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean } | null>(null);

  useEffect(() => {
    if (!native) return;
    let mounted = true;
    invoke<RemoteState>('remote_computers')
      .then(value => { if (mounted) setState(value); })
      .catch(error => { if (mounted) setFeedback({ text: String(error), error: true }); })
      .finally(() => { if (mounted) setBusy(null); });
    return () => { mounted = false; };
  }, []);

  const settings = state?.settings ?? initialSettings;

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

  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft) return;
    const ids: Settings['ids'] = {};
    for (const { id } of computers) {
      const value = draft.ids[id]?.replace(/\s/g, '');
      if (value) ids[id] = value;
    }
    const updated = { localComputer: draft.localComputer, ids };
    void run('save', async () => {
      await invoke('save_remote_computers', { settings: updated });
      setState(current => current && { ...current, settings: updated });
      setDraft(null);
      setFeedback({ text: 'Computadores salvos.' });
    });
  }

  function connect(computer: Computer) {
    void run(computer, async () => {
      await invoke('connect_remote_computer', { computer });
      setFeedback({ text: 'Continue a conexão na janela do RustDesk.' });
    });
  }

  return <section className="card remote-computers" aria-labelledby={heading}>
    <div className="device-heading">
      <h2 id={heading}>Acesso remoto</h2>
      <span className="device-badge">RustDesk</span>
    </div>
    {native && state && !state.clientInstalled && <p role="status">
      Instale o RustDesk neste computador e nos que você quer acessar.
    </p>}
    {!native && <p>Abra o Sync System desktop para configurar e conectar.</p>}
    <ul className="remote-computer-list">
      {computers.map(({ id, name }) => {
        const local = settings.localComputer === id;
        const registered = Boolean(settings.ids[id]);
        return <li key={id}>
          <div>
            <strong>{name}</strong>
            <small>{local ? 'Este computador' : registered ? 'ID cadastrado' : 'Sem ID cadastrado'}</small>
          </div>
          {!local && <div className="device-actions">
            <button
              type="button"
              className="primary-action"
              aria-label={`Conectar a ${name}`}
              disabled={Boolean(busy || draft || !registered || !settings.localComputer || !state?.clientInstalled)}
              onClick={() => connect(id)}
            >{busy === id ? 'Abrindo…' : 'Conectar'}</button>
          </div>}
        </li>;
      })}
    </ul>
    {draft ? <form className="device-settings remote-computer-settings" onSubmit={save}>
      <label>Qual computador você está usando?
        <select
          required
          disabled={Boolean(busy)}
          value={draft.localComputer ?? ''}
          onChange={event => setDraft({ ...draft, localComputer: (event.target.value || null) as Computer | null })}
        >
          <option value="">Selecione</option>
          {computers.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
        </select>
      </label>
      <p>Cadastre o ID que aparece no RustDesk de cada computador. Você pode completar a lista depois.</p>
      <div className="remote-computer-inputs">
        {computers.map(({ id, name }) => <label key={id}>ID do {name}
          <input
            type="text"
            inputMode="numeric"
            autoComplete="off"
            placeholder="ID do RustDesk"
            maxLength={24}
            disabled={Boolean(busy)}
            value={draft.ids[id] ?? ''}
            onChange={event => setDraft({ ...draft, ids: { ...draft.ids, [id]: event.target.value } })}
          />
        </label>)}
      </div>
      <div className="device-actions">
        <button type="submit" className="primary-action" disabled={Boolean(busy)}>
          {busy === 'save' ? 'Salvando…' : 'Salvar'}
        </button>
        <button type="button" disabled={Boolean(busy)} onClick={() => { setDraft(null); setFeedback(null); }}>
          Cancelar
        </button>
      </div>
    </form> : native && <div className="device-actions">
      <button
        type="button"
        disabled={Boolean(busy || !state)}
        onClick={() => { setDraft(settings); setFeedback(null); }}
      >Configurar computadores</button>
      {!state?.clientInstalled && <>
        <button
          type="button"
          disabled={Boolean(busy)}
          onClick={() => void run('guide', () => invoke('open_rustdesk_guide'))}
        >Instalar RustDesk</button>
        <button
          type="button"
          disabled={Boolean(busy)}
          onClick={() => void run('refresh', async () => setState(await invoke<RemoteState>('remote_computers')))}
        >{busy === 'refresh' ? 'Verificando…' : 'Verificar instalação'}</button>
      </>}
    </div>}
    {feedback && <div className="control-feedback" role={feedback.error ? 'alert' : 'status'}>{feedback.text}</div>}
  </section>;
}
