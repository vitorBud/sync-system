import { getVersion } from '@tauri-apps/api/app';
import { check } from '@tauri-apps/plugin-updater';
import { useEffect, useState, useSyncExternalStore } from 'react';
import { version as buildVersion } from '../../../package.json';
import { invoke } from '../../platform/invoke.ts';
import { native, windowsDesktop } from '../../platform/window';
import { createUpdates, noteLines, type Problem } from './updates';

const checkInterval = 30 * 60 * 1000;
const canUpdate = native && import.meta.env.PROD;
const notesKey = 'sync.update-notes';

const problems: Record<Problem, string> = {
  offline: 'O download não terminou. Confira a internet e tente de novo. Sua versão atual continua funcionando.',
  signature: 'O arquivo recebido não passou na conferência de assinatura e foi descartado. Nada mudou neste computador. Tente de novo mais tarde.',
  place: 'O sistema não deixou trocar o aplicativo. No Mac, mova o Sync System para Aplicativos e tente de novo.',
  space: 'Falta espaço em disco para instalar. Libere espaço e tente de novo. Sua versão atual continua funcionando.',
  unknown: 'Não foi possível instalar a atualização. Sua versão atual continua funcionando. Tente de novo.',
};

const updates = createUpdates({
  async check() {
    const found = await check({ timeout: 15_000 });
    // Uma conexão lenta ainda termina. O instalador tem algumas dezenas de megabytes.
    return found && { version: found.version, body: found.body, downloadAndInstall: onEvent => found.downloadAndInstall(onEvent, { timeout: 30 * 60_000 }) };
  },
  restart: () => invoke('restart_app'),
  remember(version, notes) {
    try { localStorage.setItem(notesKey, JSON.stringify({ version, notes })); } catch { /* As notas só deixam de aparecer depois. */ }
  },
});

/** As notas da versão em uso, guardadas quando ela foi instalada por aqui. */
function installedNotes(version: string) {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(notesKey) ?? 'null');
    if (saved && typeof saved === 'object' && 'version' in saved && 'notes' in saved && saved.version === version && typeof saved.notes === 'string') return saved.notes;
  } catch { /* Sem notas guardadas. */ }
  return '';
}

function Notes({ title, notes }: { title: string; notes: string }) {
  const lines = noteLines(notes);
  if (!lines.length) return null;
  return <details className="update-notes">
    <summary className="module-summary">{title}</summary>
    <div>{lines.map(({ kind, text }, index) => kind === 'title' ? <h3 key={index}>{text}</h3>
      : <p key={index} data-item={kind === 'item' || undefined}>{text}</p>)}</div>
  </details>;
}

export function AppUpdates({ visible, onAvailability }: {
  visible: boolean;
  onAvailability: (available: boolean) => void;
}) {
  const [version, setVersion] = useState(buildVersion);
  const state = useSyncExternalStore(updates.subscribe, updates.read);
  useEffect(() => onAvailability(Boolean(state.version)), [state.version, onAvailability]);

  useEffect(() => {
    if (!native) return;
    void getVersion().then(setVersion).catch(() => {});
    if (!canUpdate) return;
    void updates.look();
    const interval = window.setInterval(() => void updates.look(), checkInterval);
    return () => window.clearInterval(interval);
  }, []);

  if (!visible) return null;
  const { phase } = state;
  const working = phase === 'downloading' || phase === 'installing';

  return <section className="module-panel glass-surface preferences-updates" aria-labelledby="updates-title">
    <div className="preference-line">
      <div aria-live="polite">
        <h2 id="updates-title">Atualizações</h2>
        <p>Versão {version}</p>
        {phase === 'ready' ? <p><strong>Versão {state.version} instalada.</strong> Reinicie para usar. O que estiver sendo transferido continua depois.</p>
          : state.version && <p>Versão {state.version} disponível{windowsDesktop && !working ? '. O SYNC fecha para instalar e abre de novo sozinho.' : ''}</p>}
        {phase === 'downloading' && <p>{state.progress === null ? 'Baixando atualização…' : `Baixando atualização… ${state.progress}%`}</p>}
        {phase === 'installing' && <p>Instalando atualização…</p>}
        {state.latest && <p>Você já está na versão mais recente.</p>}
        {state.checkFailed && <p>Não foi possível verificar. Tente novamente em instantes.</p>}
        {state.problem && <p>{phase === 'ready' ? 'Não foi possível reiniciar. Feche e abra o Sync System.' : problems[state.problem]}</p>}
        {working && <progress max={100} value={state.progress ?? undefined} aria-label="Progresso da atualização" />}
      </div>
      {canUpdate && (phase === 'ready'
        ? <button type="button" className="ui-button ui-button-primary" onClick={() => void updates.reopen()}>Reiniciar agora</button>
        : state.version
          ? <button type="button" className="ui-button ui-button-primary" disabled={phase !== 'idle'}
              onClick={() => void updates.install()}>{state.problem ? 'Tentar de novo' : 'Atualizar agora'}</button>
          : <button type="button" className="ui-button" disabled={phase !== 'idle'}
              onClick={() => void updates.look(true)}>
              {phase === 'checking' ? 'Verificando…' : 'Verificar atualizações'}
            </button>)}
    </div>
    {state.version ? <Notes title={`O que muda na ${state.version}`} notes={state.notes} />
      : <Notes title="O que mudou nesta versão" notes={installedNotes(version)} />}
  </section>;
}
