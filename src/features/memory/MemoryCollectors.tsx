import { useState } from 'react';
import { Icon } from '../../components/layout/Icon';
import { memoryApi } from './api';
import type { CollectorState, MemoryStatus } from './types';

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

/** O histórico de arquivos é ligado em cada pasta. Aqui fica só o uso de aplicativos. */
export function MemoryCollectors({ status, busy, perform, onStatus, onFeedback }: {
  status: MemoryStatus;
  busy: boolean;
  perform: (operation: () => Promise<void>) => Promise<void>;
  onStatus: (status: MemoryStatus) => void;
  onFeedback: (message: string) => void;
}) {
  const [consent, setConsent] = useState(false);
  const collector = (status.collectors ?? []).find(item => item.kind === 'applications');
  const failing = (status.collectors ?? []).find(item => item.kind !== 'applications'
    && (item.state === 'error' || item.state === 'permissionRequired'));

  return <section className="memory-preference-section">
    <h3>Histórico de uso</h3>
    {!status.enabled && <p>Ative a memória para registrar atividades.</p>}
    {collector && <div className="memory-collector">
      <div className="memory-preference-line">
        <div className="memory-source-name">
          <span className="memory-resume-icon"><Icon name="devices" /></span>
          <div>
            <strong>Aplicativos</strong>
            <span className="memory-collector-state" key={collector.state} data-state={collector.state}>{states[collector.state]}</span>
          </div>
        </div>
        <button type="button" className="ui-button" disabled={busy || collector.state === 'unavailable'}
          aria-label={(collector.authorized ? 'Desativar ' : 'Autorizar ') + 'histórico de aplicativos'}
          onClick={() => {
            if (!collector.authorized) { setConsent(true); return; }
            void perform(async () => {
              onStatus(await memoryApi.setCollector('applications', false, collector.requiredConsentVersion));
              onFeedback('Coletor desativado. O histórico anterior foi preservado.');
            });
          }}>{collector.authorized ? 'Desativar' : 'Autorizar'}</button>
      </div>
      <p>Registra o nome do aplicativo em primeiro plano e o tempo estimado de uso.</p>
      {consent && <div className="memory-collector-consent glass-surface" role="group" aria-label="Consentimento para aplicativos">
        <p>Autorize o SYNC a salvar esses dados no banco local enquanto a memória estiver ativa.</p>
        <div className="module-tools">
          <button type="button" className="ui-button" disabled={busy} onClick={() => setConsent(false)}>Cancelar</button>
          <button type="button" className="ui-button ui-button-primary" disabled={busy} onClick={() => void perform(async () => {
            onStatus(await memoryApi.setCollector('applications', true, collector.requiredConsentVersion));
            setConsent(false);
            onFeedback('Autorização salva.');
          })}>Autorizar e ativar</button>
        </div>
      </div>}
    </div>}
    {failing && <p className="control-feedback" role="status">O histórico de pastas não está registrando agora: {states[failing.state].toLowerCase()}. Confira as pastas abaixo.</p>}
  </section>;
}
