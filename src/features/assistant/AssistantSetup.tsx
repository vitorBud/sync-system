import { useEffect, useState } from 'react';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { PrivateText } from '../../design-system/privacy/PrivateText';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { formatDateTime } from '../memory/time';
import { assistantApi, errorText, type Category, type Model, type Status } from './api';
import { categories, categoryLabels, readable, sizeText, tokensText } from './text';

const limits = [100_000, 200_000, 500_000, 1_000_000];

function useModels(provider: 'chatgpt' | 'ollama', enabled: boolean) {
  const [models, setModels] = useState<Model[]>();
  const [error, setError] = useState('');
  const [round, setRound] = useState(0);
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    setError('');
    assistantApi.models(provider).then(found => { if (active) setModels(found); })
      .catch(cause => { if (active) { setModels(undefined); setError(errorText(cause)); } });
    return () => { active = false; };
  }, [provider, enabled, round]);
  return { models, error, again: () => setRound(value => value + 1) };
}

export function AssistantSetup({ status, onStatus, onClose }: {
  status: Status; onStatus: (status: Status) => void; onClose: () => void;
}) {
  const { chatgpt } = status;
  const [busy, setBusy] = useState(false);
  const [waiting, setWaiting] = useState(status.signingIn);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const [wanted, setWanted] = useState<Category[]>(chatgpt.consent ?? []);
  const [preview, setPreview] = useState<{ category: Category; text?: string; error?: string }>();
  const offered = useModels('chatgpt', chatgpt.signedIn);
  const local = useModels('ollama', true);
  const changed = !chatgpt.consent || wanted.length !== chatgpt.consent.length || wanted.some(item => !chatgpt.consent!.includes(item));

  async function perform(operation: () => Promise<Status>, done = '') {
    setBusy(true);
    setError('');
    setMessage('');
    try { onStatus(await operation()); setMessage(done); return true; }
    catch (cause) { setError(errorText(cause)); return false; }
    finally { setBusy(false); }
  }

  async function signIn(other: boolean) {
    setWaiting(true);
    await perform(async () => {
      const next = await assistantApi.signIn(other);
      setWanted(next.chatgpt.consent ?? []);
      return next;
    });
    setWaiting(false);
  }

  const signOut = () => perform(async () => {
    const confirmed = await assistantApi.signOut();
    if (!confirmed) setError('A conexão saiu deste computador, mas a OpenAI não confirmou o encerramento. Desconecte o SYNC também nos ajustes do ChatGPT.');
    return assistantApi.status();
  }, 'Você saiu do ChatGPT neste computador.');

  const toggle = (category: Category) => setWanted(current => current.includes(category)
    ? current.filter(item => item !== category) : [...current, category]);

  async function show(category: Category) {
    if (preview?.category === category) { setPreview(undefined); return; }
    setPreview({ category });
    const next = await assistantApi.preview(category, wanted)
      .then(text => ({ category, text }), cause => ({ category, error: errorText(cause) }));
    setPreview(current => current?.category === category ? next : current);
  }

  const chosen = local.models?.find(model => model.id === status.emergency);
  const light = local.models?.filter(model => !model.heavy && model.tools !== false)
    .sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0))[0];

  return <Dialog title="IA do Assistente" className="assistant-setup" busy={busy} onCancel={() => {
    if (waiting) void assistantApi.cancelSignIn();
    onClose();
  }}>
    <section aria-labelledby="assistant-chatgpt">
      <h3 id="assistant-chatgpt">ChatGPT, com o seu plano</h3>
      {chatgpt.signedIn ? <>
        <p>Conectado{chatgpt.email && <> como <SensitiveValue kind="name" label="E-mail da conta do ChatGPT" value={chatgpt.email} /></>}.
          As perguntas usam o seu plano ou os seus créditos do ChatGPT. O SYNC não cobra nada.</p>
        <label className="assistant-field">Modelo das novas conversas
          <select className="orb-motion-select" value={chatgpt.model ?? ''} disabled={busy || !offered.models}
            onChange={event => void perform(() => assistantApi.setModel('chatgpt', event.target.value))}>
            {!chatgpt.model && <option value="">Escolha um modelo</option>}
            {chatgpt.model && !offered.models?.some(model => model.id === chatgpt.model) &&
              <option value={chatgpt.model}>{chatgpt.model}</option>}
            {offered.models?.map(model => <option key={model.id} value={model.id}>{model.name}</option>)}
          </select></label>
        {offered.error && <p className="control-feedback" role="alert">{offered.error}{' '}
          <button type="button" className="text-link" onClick={offered.again}>Tentar de novo</button></p>}
        <div className="assistant-row">
          <button type="button" className="ui-button" onClick={() => void assistantApi.openUsage().catch(cause => setError(errorText(cause)))}>Gerenciar uso</button>
          <button type="button" className="ui-button" disabled={busy} onClick={() => void signIn(true)}>Entrar com outra conta</button>
          <button type="button" className="ui-button ui-button-danger" disabled={busy} onClick={() => void signOut()}>Sair</button>
        </div>
      </> : <>
        <p>Você entra pelo site da OpenAI, no seu navegador, e autoriza o SYNC a usar o seu plano. O SYNC não vê a sua senha nem as suas conversas do ChatGPT.</p>
        <div className="assistant-row">
          <button type="button" className="ui-button ui-button-primary" disabled={busy || waiting} onClick={() => void signIn(false)}>Continuar com ChatGPT</button>
          {chatgpt.known && <button type="button" className="ui-button" disabled={busy || waiting} onClick={() => void signIn(true)}>Entrar com outra conta</button>}
        </div>
      </>}
      {waiting && <div className="assistant-row">
        <p className="motion-loading" role="status">Termine a entrada no navegador. Prazo de 5 minutos.</p>
        <button type="button" className="ui-button" onClick={() => void assistantApi.cancelSignIn()}>Cancelar entrada</button>
      </div>}
    </section>

    {chatgpt.signedIn && <section aria-labelledby="assistant-consent">
      <h3 id="assistant-consent">O que o ChatGPT pode receber</h3>
      <p>{chatgpt.consent ? `Autorizado em ${formatDateTime(chatgpt.consentAtUtcMs ?? 0)}.` : 'Nada é enviado antes da sua autorização.'}
        {' '}As suas perguntas sempre vão. Os dados abaixo só vão quando uma pergunta precisar deles.</p>
      <ul className="assistant-categories">{categories.map(category => <li key={category}>
        <label className="check-label"><input type="checkbox" checked={wanted.includes(category)} disabled={busy} onChange={() => toggle(category)} />
          <span>{categoryLabels[category].name}<small>{categoryLabels[category].hint}</small></span></label>
        <button type="button" className="text-link" aria-expanded={preview?.category === category}
          aria-label={`Prévia de ${categoryLabels[category].name}`} onClick={() => void show(category)}>
          {preview?.category === category ? 'Fechar prévia' : 'Ver prévia'}</button>
        {preview?.category === category && <div className="assistant-preview">
          {preview.error ? <p className="control-feedback" role="alert">{preview.error}</p>
            : preview.text === undefined ? <p className="motion-loading" role="status">Montando a prévia…</p>
            : <><p>Exemplo com os dados de agora. Nada foi enviado.</p><pre><PrivateText value={readable(preview.text)} /></pre></>}
        </div>}
      </li>)}</ul>
      <p className="module-note">{chatgpt.retention}</p>
      <p className="module-note">Dados recebidos de outro computador só entram se o dono permitir, em Dispositivos, no computador dele.</p>
      <div className="assistant-row">
        <button type="button" className="ui-button ui-button-primary" disabled={busy || !changed}
          onClick={() => void perform(() => assistantApi.consent(wanted), 'Autorização salva.')}>
          {chatgpt.consent ? 'Salvar autorização' : wanted.length ? 'Autorizar' : 'Autorizar só as perguntas'}</button>
        {chatgpt.consent && <button type="button" className="ui-button" disabled={busy}
          onClick={() => void perform(async () => { const next = await assistantApi.consent(null); setWanted([]); return next; }, 'Autorização retirada. O que já foi enviado não volta.')}>Retirar tudo</button>}
      </div>
    </section>}

    <section aria-labelledby="assistant-emergency">
      <h3 id="assistant-emergency">IA de emergência, neste computador</h3>
      <p>Para quando o ChatGPT não puder responder. Usa um modelo do Ollama, só quando você pedir, e nada sai daqui. Ocupa bastante memória enquanto responde e é liberado cerca de um minuto depois.</p>
      {local.error ? <p className="module-note" role="status">{local.error}{' '}
        <button type="button" className="text-link" onClick={local.again}>Procurar de novo</button></p>
        : !local.models ? <p className="motion-loading" role="status">Procurando modelos do Ollama…</p>
        : !local.models.length ? <p className="module-note">O Ollama está aberto, mas sem modelos. Instale um pequeno, de 2 a 3 GB.</p>
        : <label className="assistant-field">Modelo de emergência
          <select className="orb-motion-select" value={status.emergency ?? ''} disabled={busy}
            onChange={event => void perform(() => assistantApi.setModel('ollama', event.target.value))}>
            {!chosen && <option value="">Escolha um modelo</option>}
            {local.models.map(model => <option key={model.id} value={model.id}>
              {model.name}{model.bytes ? ` · ${sizeText(model.bytes)}` : ''}{model.heavy ? ' · pesado para este computador' : model === light ? ' · recomendado' : ''}</option>)}
          </select></label>}
      {chosen?.heavy && <p className="control-feedback" role="status">Este modelo ocupa boa parte da memória deste computador e pode deixar tudo lento.{light ? ` Prefira o ${light.name}.` : ' Prefira um de até 3 GB.'}</p>}
      {chosen?.tools === false && <p className="control-feedback" role="status">Este modelo não faz consultas. Ele conversa, mas não enxerga os dados do SYNC.</p>}
    </section>

    <section aria-labelledby="assistant-limit">
      <h3 id="assistant-limit">Limite por conversa</h3>
      <label className="assistant-field">Ao chegar nele, o Assistente para e pergunta antes de gastar mais do seu plano
        <select className="orb-motion-select" value={status.tokenLimit} disabled={busy}
          onChange={event => void perform(() => assistantApi.setLimit(Number(event.target.value)))}>
          {[...new Set([...limits, status.tokenLimit])].sort((a, b) => a - b).map(limit =>
            <option key={limit} value={limit}>{tokensText(limit)} tokens</option>)}
        </select></label>
    </section>

    {error && <p className="control-feedback" role="alert">{error}</p>}
    {message && !error && <p className="control-feedback" role="status">{message}</p>}
    <div className="sync-dialog-actions"><DialogDismiss className="ui-button" disabled={busy && !waiting}>Fechar</DialogDismiss></div>
  </Dialog>;
}
