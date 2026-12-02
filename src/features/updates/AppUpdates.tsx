import { getVersion } from '@tauri-apps/api/app';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { useCallback, useEffect, useRef, useState } from 'react';

const checkInterval = 30 * 60 * 1000;

export function AppUpdates() {
  const [version, setVersion] = useState('');
  const [newVersion, setNewVersion] = useState('');
  const [phase, setPhase] = useState<'checking' | 'installing' | null>(null);
  const [feedback, setFeedback] = useState('');
  const [progress, setProgress] = useState<number | null>(null);
  const busy = useRef(false);
  const pending = useRef<Update | null>(null);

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
    void getVersion().then(setVersion).catch(() => {});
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

  return <footer className={'app-updates' + (newVersion ? ' update-available' : '')}
    aria-label="Atualizações do Sync System">
    <div className="update-info" aria-live="polite">
      {newVersion
        ? <strong>Nova versão disponível · {newVersion}</strong>
        : version && <span>Versão {version}</span>}
      {feedback && <span>{feedback}{phase === 'installing' && progress !== null ? ' ' + progress + '%' : ''}</span>}
    </div>
    {newVersion
      ? <button type="button" className="soft-btn" disabled={phase !== null}
          onClick={() => void installUpdate()}>Atualizar agora</button>
      : <button type="button" className="text-link" disabled={phase !== null}
          onClick={() => void checkForUpdates(true)}>
          {phase === 'checking' ? 'Verificando…' : 'Verificar atualizações'}
        </button>}
  </footer>;
}
