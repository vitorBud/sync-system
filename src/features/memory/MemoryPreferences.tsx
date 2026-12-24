import { useEffect, useRef, useState, type FormEvent } from 'react';
import { SensitiveInput, SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { Dialog, DialogDismiss } from '../../components/Dialog';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import { MemoryCollectors } from './MemoryCollectors';
import { MemoryFolders } from './MemoryFolders';
import { MemoryIndexSources } from './MemoryIndexSources';
import { formatDateTime } from './time';
import type { DeviceIdentity, Exclusion, MemoryStatus, RecordCounts, Retention, MemoryPreferences as Preferences } from './types';

type Panel = 'preferences' | 'consent' | 'clear' | 'retention';
type Storage = { preferences: Preferences; identity: DeviceIdentity; counts: RecordCounts | null; exclusions: Exclusion[] };

const availableDays = [7, 30, 90, 180, 365];
const panelTitles: Record<Panel, string> = {
  preferences: 'Privacidade da memória',
  consent: 'Ativar a memória',
  clear: 'Limpar o histórico da memória?',
  retention: 'Aplicar o prazo de retenção?',
};

export function MemoryPreferences({ initialPanel, status, onClose, onPreferences, onHistoryChange, onStatus, liveRevision }: {
  initialPanel: 'preferences' | 'consent';
  status: MemoryStatus;
  onClose: () => void;
  onPreferences: (value: Preferences) => void;
  onHistoryChange: () => void;
  onStatus: (status: MemoryStatus) => void;
  liveRevision: number;
}) {
  const [panel, setPanel] = useState<Panel>(initialPanel);
  const [storage, setStorage] = useState<Storage>();
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const [error, setError] = useState('');
  const [feedback, setFeedback] = useState('');
  const [retentionDays, setRetentionDays] = useState<number | null>();
  const [kind, setKind] = useState<Exclusion['kind']>('app');
  const [value, setValue] = useState('');

  useEffect(() => {
    let active = true;
    Promise.all([memoryApi.preferences(), memoryApi.identity(), memoryApi.counts(), memoryApi.exclusions()])
      .then(([preferences, identity, counts, exclusions]) => {
        if (active) setStorage({ preferences, identity, counts, exclusions });
      }).catch(failure => {
        if (active) setError(memoryErrorMessage(failure, 'Não foi possível carregar as preferências.'));
      });
    return () => { active = false; };
  }, [attempt]);

  useEffect(() => {
    if (!liveRevision) return;
    let active = true;
    void memoryApi.counts().then(counts => {
      if (active) setStorage(current => current && { ...current, counts });
    }).catch(() => {});
    return () => { active = false; };
  }, [liveRevision]);

  async function perform(operation: () => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    setFeedback('');
    try {
      await operation();
    } catch (failure) {
      setError(memoryErrorMessage(failure, 'Não foi possível concluir a operação.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  function returnToPreferences() {
    if (initialPanel === 'consent' && panel === 'consent') {
      onClose();
      return;
    }
    setError('');
    setFeedback('');
    setPanel('preferences');
  }

  function openPanel(next: Panel) {
    setPanel(next);
    setError('');
    setFeedback('');
  }

  function update(callback: (current: Storage) => Storage) {
    setStorage(current => current && callback(current));
  }

  function saved(preferences: Preferences) {
    update(current => ({ ...current, preferences }));
    onPreferences(preferences);
  }

  async function updateCounts() {
    onHistoryChange();
    update(current => ({ ...current, counts: null }));
    try {
      const counts = await memoryApi.counts();
      update(current => ({ ...current, counts }));
    } catch {
      setError('A alteração foi salva. Não foi possível atualizar as contagens.');
    }
  }

  function setRetention(retention: Retention) {
    return perform(async () => {
      saved(await memoryApi.setRetention(retention));
      setRetentionDays(undefined);
      setPanel('preferences');
      setFeedback('Prazo de retenção atualizado.');
      await updateCounts();
    });
  }

  function addExclusion(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!value.trim()) return;
    void perform(async () => {
      const exclusion = await memoryApi.addExclusion({ kind, value });
      update(current => ({ ...current, exclusions: [...current.exclusions, exclusion] }));
      setValue('');
      setFeedback('Exclusão adicionada.');
    });
  }

  const settings = storage?.preferences;
  const chosenRetention = retentionDays === undefined ? settings?.retentionDays : retentionDays;
  const isPreferences = panel === 'preferences';
  const confirmationFooter = (close: () => void) => <div className="sync-dialog-actions">
    <DialogDismiss className="ui-button" autoFocus disabled={busy}>Cancelar</DialogDismiss>
    {panel === 'consent' && <button className="ui-button ui-button-primary" type="button"
      disabled={!settings || busy} onClick={() => void perform(async () => {
        saved(await memoryApi.enable(status.requiredConsentVersion));
        if (initialPanel === 'consent') close();
        else {
          setPanel('preferences');
          setFeedback('Preferências da memória habilitadas.');
        }
      })}>Aceitar e ativar</button>}
    {panel === 'retention' && <button className="ui-button ui-button-primary" type="button" disabled={busy}
      onClick={() => {
        if (typeof chosenRetention === 'number') void setRetention({ mode: 'limited', days: chosenRetention });
      }}>Aplicar {chosenRetention} dias</button>}
    {panel === 'clear' && <button className="ui-button ui-button-danger" type="button" disabled={busy}
      onClick={() => void perform(async () => {
        await memoryApi.clearHistory(true);
        setPanel('preferences');
        setFeedback('Histórico apagado.');
        await updateCounts();
      })}>Limpar histórico</button>}
  </div>;

  return <Dialog title={panelTitles[panel]} className={isPreferences ? 'memory-preferences-dialog' : 'memory-confirm-dialog'}
    busy={busy} animateDismiss={isPreferences || (panel === 'consent' && initialPanel === 'consent')}
    onCancel={isPreferences ? onClose : returnToPreferences}>
    {close => <>{panel === 'consent' && <div className="memory-consent">
      <p>O SYNC Memory organiza sua atividade digital em um banco local neste computador.</p>
      <p>Cada coletor exige autorização própria. As autorizações já salvas voltam a valer ao reativar a memória.</p>
      <p>Você poderá pausar ou desativar a memória, definir o prazo de retenção e excluir seu histórico.</p>
      <small>Consentimento · versão {status.requiredConsentVersion}</small>
    </div>}
    {panel === 'retention' && <p className="sync-dialog-description">
      Registros anteriores ao prazo de {chosenRetention} dias serão excluídos ao aplicar. Sessões em aberto serão preservadas.
    </p>}
    {panel === 'clear' && <p className="sync-dialog-description">
      Todos os eventos e sessões deste banco serão apagados. A identidade, as preferências e os arquivos do computador serão preservados.
    </p>}

    {!storage && (error ? <div className="memory-preferences-feedback">
      <p className="control-feedback" role="alert">{error}</p>
      <button className="ui-button" type="button" onClick={() => { setError(''); setAttempt(current => current + 1); }}>Tentar novamente</button>
    </div> : <p role="status" className="module-note">Carregando preferências…</p>)}

    {isPreferences && storage && <div className="memory-preferences-content">
      <section className="memory-preference-section">
        <div className="memory-preference-line memory-privacy-overview">
          <div>
            <h3>Memória neste computador</h3>
            <p>{!storage.preferences.enabled ? 'Desativada' : storage.preferences.paused ? 'Coleta pausada'
              : status.collectionAvailable ? 'Ativa' : 'Coleta automática indisponível'} · Banco local</p>
            <p>Você escolhe quais fontes podem registrar atividades.</p>
          </div>
          <div className="module-tools">
            {storage.preferences.enabled ? <>
              <button className="ui-button" type="button" disabled={busy} onClick={() => void perform(async () => {
                saved(await memoryApi.setPaused(!storage.preferences.paused));
              })}>{storage.preferences.paused ? 'Retomar coleta' : 'Pausar coleta'}</button>
              <button className="ui-button" type="button" disabled={busy} onClick={() => void perform(async () => {
                saved(await memoryApi.disable());
              })}>Desativar</button>
            </> : <button className="ui-button ui-button-primary" type="button" disabled={busy}
              onClick={() => openPanel('consent')}>Ativar memória</button>}
          </div>
        </div>
      </section>
      <section className="memory-preference-section">
        <h3>Dados armazenados</h3>
        <p>Histórico neste computador{storage.counts && <span className="memory-counts"
          key={storage.counts.activityEvents + ':' + storage.counts.usageSessions}>
          { ` · ${storage.counts.activityEvents} ${storage.counts.activityEvents === 1 ? 'evento' : 'eventos'}`
            + ` · ${storage.counts.usageSessions} ${storage.counts.usageSessions === 1 ? 'sessão' : 'sessões'}` }
        </span>}</p>
        <details>
          <summary className="module-summary">Identidade e consentimento</summary>
          <dl className="memory-details">
            <div><dt>Identidade local</dt><dd><SensitiveValue kind="identifier" label="Identidade da instalação" value={storage.identity.id} /></dd></div>
            <div><dt>Instalação criada em</dt><dd>{formatDateTime(storage.identity.createdAtUtcMs)}</dd></div>
            {storage.preferences.consentedAtUtcMs !== null && <div><dt>Último aceite</dt>
              <dd>{formatDateTime(storage.preferences.consentedAtUtcMs)} · versão {storage.preferences.consentVersion}</dd></div>}
          </dl>
          <button type="button" className="ui-button" disabled={busy} onClick={() => void perform(async () => {
            await navigator.clipboard.writeText(storage.identity.id);
            setFeedback('Identidade copiada.');
          })}>Copiar identidade</button>
        </details>
      </section>
      <MemoryCollectors status={status} busy={busy} perform={perform} onStatus={onStatus} onFeedback={setFeedback} />
      <MemoryFolders enabled={storage.preferences.enabled} paused={storage.preferences.paused} />
      <MemoryIndexSources enabled={storage.preferences.enabled} paused={storage.preferences.paused} />
      <form className="memory-preference-section memory-retention" onSubmit={event => {
        event.preventDefault();
        if (chosenRetention === null) void setRetention({ mode: 'unlimited' });
        else if (typeof chosenRetention === 'number') openPanel('retention');
      }}>
        <label htmlFor="memory-retention">Por quanto tempo guardar o histórico</label>
        <div className="memory-preference-line">
          <select className="memory-field" id="memory-retention" value={chosenRetention ?? 'unlimited'} disabled={busy}
            onChange={event => setRetentionDays(event.target.value === 'unlimited' ? null : Number(event.target.value))}>
            {availableDays.map(days => <option key={days} value={days}>{days} dias</option>)}
            <option value="unlimited">Histórico ilimitado</option>
          </select>
          <button className="ui-button" type="submit" disabled={busy || chosenRetention === storage.preferences.retentionDays}>Aplicar</button>
        </div>
      </form>
      <section className="memory-preference-section">
        <h3>Exclusões</h3>
        <p>Exclusões impedem novas coletas e preservam o histórico anterior.</p>
        <form className="memory-exclusion-form" onSubmit={addExclusion}>
          <label>Tipo
            <select className="memory-field" value={kind} disabled={busy} onChange={event => {
              setKind(event.target.value === 'folder' ? 'folder' : 'app');
            }}>
              <option value="app">Aplicativo</option>
              <option value="folder">Pasta</option>
            </select>
          </label>
          <SensitiveInput key={kind} kind={kind === 'app' ? 'identifier' : 'path'} label={kind === 'app' ? 'Nome ou identificador' : 'Caminho absoluto'}
            value={value} disabled={busy} maxLength={kind === 'app' ? 255 : 4096} onChange={setValue} required />
          <button className="ui-button" type="submit" disabled={busy || !value.trim()}>Adicionar</button>
        </form>
        {storage.exclusions.length > 0 ? <ul className="memory-exclusions">
          {storage.exclusions.map(item => <li key={item.kind + ':' + item.value}>
            <span><small>{item.kind === 'folder' ? 'Pasta' : 'Aplicativo'}</small>
              <SensitiveValue kind={item.kind === 'folder' ? 'path' : 'identifier'} label="Exclusão da Memória" value={item.value} /></span>
            <button className="icon-button ui-button-danger" type="button" aria-label="Remover exclusão"
              disabled={busy} onClick={() => void perform(async () => {
                const removed = await memoryApi.removeExclusion(item);
                update(current => ({ ...current, exclusions: current.exclusions.filter(
                  exclusion => exclusion.kind !== item.kind || exclusion.value !== item.value,
                ) }));
                setFeedback(removed ? 'Exclusão removida.' : 'A exclusão já foi removida.');
              })}><Icon name="close" /></button>
          </li>)}
        </ul> : <p>Nenhuma exclusão cadastrada.</p>}
      </section>
      <section className="memory-preference-section memory-preference-line">
        <div><h3>Histórico</h3><p>Apague os eventos e sessões deste banco.</p></div>
        <button className="ui-button ui-button-danger" type="button" disabled={busy}
          onClick={() => openPanel('clear')}>Limpar histórico</button>
      </section>
    </div>}
    {storage && error && <p className="control-feedback memory-preferences-message" role="alert">{error}</p>}
    {feedback && <p className="control-feedback memory-preferences-message" role="status">{feedback}</p>}
    {isPreferences ? <div className="sync-dialog-actions">
      <DialogDismiss className="ui-button" disabled={busy}>Fechar</DialogDismiss>
    </div> : confirmationFooter(close)}</>}
  </Dialog>;
}
