import { getVersion } from '@tauri-apps/api/app';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { useCallback, useEffect, useRef, useState } from 'react';
import { version as buildVersion } from '../../../package.json';
import { Icon } from '../../components/layout/Icon';
import { native } from '../../platform/window';

const checkInterval = 30 * 60 * 1000;
const canUpdate = native && import.meta.env.PROD;

export function AppUpdates({ collapsed }: { collapsed: boolean }) {
  const [version, setVersion] = useState(buildVersion);
  const [newVersion, setNewVersion] = useState('');
  const [phase, setPhase] = useState<'checking' | 'installing' | null>(null);
  const [feedback, setFeedback] = useState('');
  const [progress, setProgress] = useState<number | null>(null);
  const busy = useRef(false);
  const pending = useRef<Update | null>(null);
  const summary = useRef<HTMLElement>(null);

  const checkForUpdates = useCallback(async (manual = false) => {
    if (busy.current || pending.current) return;
    busy.current = true;
    setPhase('checking');
    if (manual) setFeedback('');
    try {
      const update = await check({ timeout: 15000 });
      if (update) {
        pending.current = update;
        setNewVersion(update.version);
        setFeedback('');
      } else if (manual) {
        setFeedback('Você já está na versão mais recente.');
      }
    } catch {
      if (manual) setFeedback('Não foi possível verificar. Tente novamente em instantes.');
    } finally {
      busy.current = false;
      setPhase(null);
    }
  }, []);

  useEffect(() => {
    if (!native) return;
    void getVersion().then(setVersion).catch(() => {});
    if (!canUpdate) return;
    void checkForUpdates();
    const interval = window.setInterval(() => void checkForUpdates(), checkInterval);
    return () => window.clearInterval(interval);
  }, [checkForUpdates]);

  async function installUpdate() {
    const update = pending.current;
    if (!update || busy.current) return;
    busy.current = true;
    setPhase('installing');
    setFeedback('Baixando atualização…');
    setProgress(null);
    let downloaded = 0;
    let total = 0;
    try {
      await update.downloadAndInstall(event => {
        if (event.event === 'Started') total = event.data.contentLength ?? 0;
        if (event.event === 'Progress' && total > 0) {
          downloaded += event.data.chunkLength;
          setProgress(Math.min(100, Math.floor(downloaded / total * 100)));
        }
        if (event.event === 'Finished') setFeedback('Instalando atualização…');
      }, { timeout: 120000 });
      pending.current = null;
      setNewVersion('');
      setFeedback('Atualização instalada. Reabra o Sync para usar a nova versão.');
    } catch {
      setProgress(null);
      setFeedback('Não foi possível instalar a atualização. Tente novamente.');
    } finally {
      busy.current = false;
      setPhase(null);
    }
  }

  const versionLabel = `Versão ${version}`;
  const updatesLabel = `Atualizações · ${newVersion ? `Versão ${newVersion} disponível` : versionLabel}`;

  return <footer className="sidebar-footer">
    {canUpdate ? <details className="sidebar-updates"
      onKeyDown={event => {
        if (event.key !== 'Escape' || !event.currentTarget.open) return;
        event.currentTarget.open = false;
        summary.current?.focus();
      }}
      onBlur={event => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) event.currentTarget.open = false;
      }}>
      <summary ref={summary} className="sidebar-item" aria-label={updatesLabel}
        data-tooltip={collapsed ? updatesLabel : undefined}>
        <Icon name="updates" />
        <span className="sidebar-label sidebar-update-label">Atualizações <small>{versionLabel}</small></span>
        {newVersion && <span className="update-indicator" aria-hidden="true" />}
      </summary>
      <section className="update-panel ui-panel" aria-label="Atualizações do Sync System">
        <div className="update-info" aria-live="polite">
          <h2>{newVersion ? `Versão ${newVersion} disponível` : versionLabel}</h2>
          {feedback && <p>{feedback}{phase === 'installing' && progress !== null ? ' ' + progress + '%' : ''}</p>}
        </div>
        {newVersion
          ? <button type="button" className="ui-button ui-button-primary" disabled={phase !== null}
              onClick={() => void installUpdate()}>Atualizar agora</button>
          : <button type="button" className="ui-button" disabled={phase !== null}
              onClick={() => void checkForUpdates(true)}>
              {phase === 'checking' ? 'Verificando…' : 'Verificar atualizações'}
            </button>}
      </section>
    </details> : <span className="sidebar-version" tabIndex={collapsed ? 0 : undefined}
      aria-label={collapsed ? versionLabel : undefined} data-tooltip={collapsed ? versionLabel : undefined}>
      <Icon name="info" /><span className="sidebar-label">{versionLabel}</span>
    </span>}
  </footer>;
}
