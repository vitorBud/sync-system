import { useEffect, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { maskedText } from '../../design-system/privacy/textPatterns';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { connectApi, connectError, shareLabels, type Peer, type ShareCategory, type ShareChoices, type ShareGrant, type ShareScope } from './api';

const projectCategories: ShareCategory[] = ['projects', 'git', 'continuity'];
const sameScope = (a: ShareScope, b: ShareScope) => a.id === b.id && a.authorizedAtUtcMs === b.authorizedAtUtcMs;

export function ShareDialog({ peer, dismiss }: { peer: Peer; dismiss: () => void }) {
  const [choices, setChoices] = useState<ShareChoices>();
  const [grant, setGrant] = useState<ShareGrant>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [clear, setClear] = useState(false);
  useEffect(() => {
    let current = true;
    void connectApi.sharing(peer.fingerprint).then(([existing, sources]) => {
      if (current) {
        setChoices(sources);
        setGrant({
          ...existing,
          folders: existing.folders.filter(scope => sources.folders.some(item => sameScope(item.scope, scope))),
          projects: existing.projects.filter(scope => sources.projects.some(item => sameScope(item.scope, scope))),
        });
      }
    }).catch(cause => { if (current) setError(connectError(cause)); });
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

  return <Dialog title="Permissões de compartilhamento" onCancel={dismiss} busy={busy}>
    {close => <>
      <p>Dispositivo <SensitiveValue kind="name" label="Nome do dispositivo pareado" value={peer.name} /></p>
      {!grant && !error && <p className="motion-loading" role="status">Consultando fontes autorizadas…</p>}
      {grant && choices && !clear && <>
        <p>Escolha o que este dispositivo poderá copiar. Arquivos compartilham nome e tipo. Git compartilha branch e hash.</p>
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
            <legend>{kind === 'folders' ? 'Pastas do índice pessoal' : 'Projetos autorizados'}</legend>
            {!choices[kind].length && <p>Autorize uma fonte correspondente na Memória.</p>}
            {choices[kind].map(item => <label className="check-label" key={item.scope.id}>
              <input type="checkbox" checked={grant[kind].some(scope => sameScope(scope, item.scope))}
                onChange={() => toggleScope(kind, item.scope)} />{maskedText(item.label)}
            </label>)}
          </fieldset>)}
        <button className="ui-button" type="button" disabled={busy} onClick={() => setClear(true)}>Apagar cópias recebidas</button>
      </>}
      {clear && <p>Apagar as cópias recebidas deste computador? Novas informações autorizadas poderão voltar a aparecer.</p>}
      {error && <p className="control-feedback" role="alert">{error}</p>}
      <div className="sync-dialog-actions">
        {clear ? <>
          <button type="button" className="ui-button" disabled={busy} onClick={() => setClear(false)}>Voltar</button>
          <button type="button" className="ui-button ui-button-danger" disabled={busy}
            onClick={() => void perform(() => connectApi.clearReceived(peer.fingerprint), () => close())}>Apagar cópias</button>
        </> : <>
          <DialogDismiss className="ui-button">Cancelar</DialogDismiss>
          {grant && <button type="button" className="ui-button ui-button-primary" disabled={busy}
            onClick={() => void perform(() => connectApi.saveSharing(peer.fingerprint, grant), () => close())}>Salvar permissões</button>}
        </>}
      </div>
    </>}
  </Dialog>;
}
