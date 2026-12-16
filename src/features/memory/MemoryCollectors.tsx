import { useEffect, useState } from 'react';
import { SensitiveValue } from '../../design-system/privacy/SensitiveValue';
import { Icon } from '../../components/layout/Icon';
import { memoryApi, memoryErrorMessage } from './api';
import type { CollectorKind, CollectorState, MemoryStatus, WatchedFolder } from './types';

const labels: Record<CollectorKind, string> = {
  applications: 'Aplicativos',
  files: 'Arquivos',
  downloads: 'Downloads',
};
const explanations: Record<CollectorKind, string> = {
  applications: 'Registra o nome do aplicativo em primeiro plano e o tempo estimado de uso.',
  files: 'Registra nome, localização e tipo de alteração nas pastas escolhidas.',
  downloads: 'Registra novos arquivos estáveis nas pastas escolhidas. O SYNC não coleta o endereço de origem.',
};
const states: Record<CollectorState, string> = {
  disabled: 'Desativado',
  awaitingConsent: 'Aguardando consentimento',
  initializing: 'Inicializando',
  recording: 'Registrando',
  idle: 'Sem atividade',
  paused: 'Pausado',
  unavailable: 'Indisponível nesta plataforma',
  permissionRequired: 'Permissão do sistema necessária',
  error: 'Erro no coletor',
  noFolders: 'Sem pastas acessíveis autorizadas',
};
const icons = { applications: 'devices', files: 'file', downloads: 'updates' } as const;

export function MemoryCollectors({ status, busy, perform, onStatus, onFeedback }: {
  status: MemoryStatus;
  busy: boolean;
  perform: (operation: () => Promise<void>) => Promise<void>;
  onStatus: (status: MemoryStatus) => void;
  onFeedback: (message: string) => void;
}) {
  const [folders, setFolders] = useState<WatchedFolder[]>();
  const [loadError, setLoadError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const [consent, setConsent] = useState<CollectorKind>();

  useEffect(() => {
    let active = true;
    memoryApi.watchedFolders().then(result => {
      if (active) setFolders(result);
    }).catch(error => {
      if (active) setLoadError(memoryErrorMessage(error, 'Não foi possível consultar as pastas autorizadas.'));
    });
    return () => { active = false; };
  }, [attempt]);

  return <section className="memory-preference-section">
    <h3>Fontes da memória</h3>
    {!status.enabled && <p>Ative a memória para que os coletores autorizados possam registrar atividades.</p>}
    {(status.collectors ?? []).map(collector => {
      const kind = collector.kind;
      const canChoose = kind !== 'applications' && collector.state !== 'unavailable';
      return <div className="memory-collector" key={kind}>
        <div className="memory-preference-line">
          <div className="memory-source-name">
            <span className="memory-resume-icon"><Icon name={icons[kind]} /></span>
            <div>
              <strong>{labels[kind]}</strong>
              <span className="memory-collector-state" key={collector.state} data-state={collector.state}>{states[collector.state]}</span>
            </div>
          </div>
          <button type="button" className="ui-button" disabled={busy || collector.state === 'unavailable'}
            aria-label={(collector.authorized ? 'Desativar ' : 'Configurar ') + labels[kind]}
            onClick={() => {
              if (!collector.authorized) { setConsent(kind); return; }
              void perform(async () => {
                onStatus(await memoryApi.setCollector(kind, false, collector.requiredConsentVersion));
                onFeedback('Coletor desativado. O histórico anterior foi preservado.');
              });
            }}>{collector.authorized ? 'Desativar' : 'Autorizar'}</button>
        </div>
        <p>{explanations[kind]}</p>
        {consent === kind && <div className="memory-collector-consent glass-surface" role="group"
          aria-label={'Consentimento para ' + labels[kind]}>
          <p>Autorize este coletor a salvar esses dados no banco local enquanto a memória estiver ativa.</p>
          <div className="module-tools">
            <button type="button" className="ui-button" disabled={busy} onClick={() => setConsent(undefined)}>Cancelar</button>
            <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => void perform(async () => {
              onStatus(await memoryApi.setCollector(kind, true, collector.requiredConsentVersion));
              setConsent(undefined);
              onFeedback('Autorização salva.');
            })}>Autorizar e ativar</button>
          </div>
        </div>}
        {canChoose && <details className="memory-watched-folders">
          <summary className="memory-quiet-action">Pastas autorizadas <Icon name="chevron" /></summary>
          {folders?.every(folder => folder.kind !== kind) && <p>Nenhuma pasta autorizada para esta fonte.</p>}
          {folders?.some(folder => folder.kind === kind) && <ul className="memory-exclusions">
            {folders.filter(folder => folder.kind === kind).map(folder => <li key={folder.id}>
              <SensitiveValue kind="path" label="Pasta autorizada" value={folder.path} />
              <button type="button" className="icon-button ui-button-danger" disabled={busy}
                aria-label="Remover autorização da pasta" onClick={() => void perform(async () => {
                  setFolders(await memoryApi.revokeFolder(folder.id));
                  onFeedback('Pasta removida do monitoramento. Os arquivos foram preservados.');
                })}><Icon name="close" /></button>
            </li>)}
          </ul>}
          <button type="button" className="ui-button" disabled={busy || !folders}
            aria-label={'Autorizar pasta para ' + labels[kind]} onClick={() => void perform(async () => {
              const updated = await memoryApi.chooseFolder(kind);
              if (updated) {
                setFolders(updated);
                onFeedback('Pasta autorizada.');
              }
            })}>Escolher e autorizar pasta</button>
        </details>}
      </div>;
    })}
    {loadError && <div className="memory-preferences-feedback">
      <p role="alert">{loadError}</p>
      <button type="button" className="ui-button" onClick={() => {
        setLoadError('');
        setAttempt(value => value + 1);
      }}>Tentar novamente</button>
    </div>}
  </section>;
}
