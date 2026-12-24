import { useEffect, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { connectApi, connectError, grantGap, projectCategories, shareLabels, type Peer, type ShareCategory, type ShareChoices, type ShareGrant, type ShareScope } from './api';

const sameScope = (a: ShareScope, b: ShareScope) => a.id === b.id && a.authorizedAtUtcMs === b.authorizedAtUtcMs;

export function ShareDialog({ peer, dismiss }: { peer: Peer; dismiss: () => void }) {
  const [choices, setChoices] = useState<ShareChoices>();
  const [grant, setGrant] = useState<ShareGrant>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [clear, setClear] = useState(false);
  const [stale, setStale] = useState(false);
  const [external, setExternal] = useState<boolean>();
  const gap = grant && grantGap(grant);
  useEffect(() => {
    let current = true;
    void connectApi.sharing(peer.fingerprint).then(([existing, sources]) => {
      if (current) {
        setChoices(sources);
        const folders = existing.folders.filter(scope => sources.folders.some(item => sameScope(item.scope, scope)));
        const projects = existing.projects.filter(scope => sources.projects.some(item => sameScope(item.scope, scope)));
        setStale(folders.length < existing.folders.length || projects.length < existing.projects.length);
        setGrant({ ...existing, folders, projects });
      }
    }).catch(cause => { if (current) setError(connectError(cause)); });
    void connectApi.assistantUse(peer.fingerprint).then(allowed => { if (current) setExternal(allowed); }).catch(() => {});
    return () => { current = false; };
  }, [peer.fingerprint]);

  function toggleCategory(category: ShareCategory) {
    setGrant(previous => {
      if (!previous) return previous;
      const categories = previous.categories.includes(category)
        ? previous.categories.filter(item => item !== category) : [...previous.categories, category];
      return { categories,
        folders: categories.includes('files') ? previous.folders : [],
        projects: categories.some(item => projectCategories.includes(item)) ? previous.projects : [] };
    });
  }

  function toggleScope(kind: 'folders' | 'projects', scope: ShareScope) {
    setGrant(previous => previous && ({ ...previous,
      [kind]: previous[kind].some(item => sameScope(item, scope))
        ? previous[kind].filter(item => !sameScope(item, scope)) : [...previous[kind], scope],
    }));
  }

  async function perform(operation: () => Promise<void>, finish: () => void) {
    setBusy(true);
    setError('');
    try { await operation(); finish(); }
    catch (cause) { setError(connectError(cause)); }
    finally { setBusy(false); }
  }

  return <Dialog title="Permissões de compartilhamento" className="share-dialog" onCancel={dismiss} busy={busy}>
    {close => <>
      <p>Dispositivo <SensitiveValue kind="name" label="Nome do dispositivo pareado" value={peer.name} /></p>
      {!grant && !error && <p className="motion-loading" role="status">Consultando fontes autorizadas…</p>}
      {grant && choices && !clear && <>
        <p>Escolha o que este dispositivo poderá copiar. Arquivos compartilham nome e tipo. Git compartilha branch e hash.</p>
        {stale && <p className="control-feedback" role="status">Uma fonte escolhida antes foi removida, autorizada de novo ou está indisponível. Confira a seleção e salve.</p>}
        <fieldset disabled={busy}>
          <legend>Categorias</legend>
          {(Object.keys(shareLabels) as ShareCategory[]).map(category => <label className="check-label" key={category}>
            <input type="checkbox" checked={grant.categories.includes(category)} onChange={() => toggleCategory(category)} />
            {shareLabels[category]}
          </label>)}
        </fieldset>
        {(['folders', 'projects'] as const).filter(kind => kind === 'folders' ?
          grant.categories.includes('files') : grant.categories.some(category => projectCategories.includes(category)))
          .map(kind => <fieldset key={kind} disabled={busy}>
            <legend>{kind === 'folders' ? 'Pastas' : 'Projetos autorizados'}</legend>
            {kind === 'folders' ? <p>{choices.folders.length ? 'Aparecem aqui as pastas com a busca ligada.'
              : 'Ligue a busca de uma pasta em Memória, Fontes e privacidade.'}</p>
              : !choices.projects.length && <p>Autorize um projeto na Memória.</p>}
            {choices[kind].map(item => <label className="check-label" key={item.scope.id}>
              <input type="checkbox" checked={grant[kind].some(scope => sameScope(scope, item.scope))}
                onChange={() => toggleScope(kind, item.scope)} />{maskedText(item.label)}
            </label>)}
          </fieldset>)}
        {external !== undefined && <fieldset disabled={busy}>
          <legend>Assistente do outro computador</legend>
          <label className="check-label"><input type="checkbox" checked={external} onChange={() => {
            const allowed = !external;
            void perform(() => connectApi.allowAssistant(peer.fingerprint, allowed), () => setExternal(allowed));
          }} />Pode enviar as cópias recebidas daqui a uma IA externa, como o ChatGPT</label>
          <p>Começa desligado e vale na hora. Ao desligar, o outro computador para de usar as cópias na próxima conexão. O que já foi enviado não volta.</p>
        </fieldset>}
        <button className="ui-button" type="button" disabled={busy} onClick={() => setClear(true)}>Apagar cópias recebidas</button>
      </>}
      {clear && <p>Apagar as cópias recebidas deste computador? Para receber tudo de novo depois, use Sincronizar novamente.</p>}
      {gap && !clear && <p id="share-gap" className="control-feedback" role="status">{gap === 'noFolder'
        ? 'Escolha ao menos uma pasta ou desmarque Metadados de arquivos.'
        : 'Escolha ao menos um projeto ou desmarque Projetos, Git e Continuidade digital.'}</p>}
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="sync-dialog-actions">
        {clear ? <>
          <button type="button" className="ui-button" disabled={busy} onClick={() => setClear(false)}>Voltar</button>
          <button type="button" className="ui-button ui-button-danger" disabled={busy}
            onClick={() => void perform(() => connectApi.clearReceived(peer.fingerprint), () => close())}>Apagar cópias</button>
        </> : <>
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          {grant && <button type="button" className="ui-button ui-button-primary" disabled={busy || !!gap}
            aria-describedby={gap ? 'share-gap' : undefined}
            onClick={() => void perform(() => connectApi.saveSharing(peer.fingerprint, grant), () => close())}>Salvar permissões</button>}
        </>}
      </div>
    </>}
  </Dialog>;
}
